mod client;
mod clipboard;
mod tui;

use std::path::PathBuf;

use anyhow::{bail, Result};
use chrono::Utc;
use clap::{Parser, Subcommand};
use omavpn_core::models::{DaemonStatus, Profile, Subscription};
use omavpn_core::storage::Storage;
use omavpn_core::{parser, ping, subscription, DEFAULT_SOCKET_PATH};
use serde_json::json;

use crate::client::DaemonClient;

#[derive(Debug, Parser)]
#[command(
    name = "omavpn",
    version,
    about = "Console/TUI VPN client for Omarchy powered by sing-box"
)]
struct Cli {
    /// Path to omavpnd Unix socket
    #[arg(long, global = true, default_value = DEFAULT_SOCKET_PATH)]
    socket: PathBuf,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Launch interactive TUI (default when no subcommand is given)
    Tui,
    /// Connect to the selected profile (or first profile matching query)
    Up {
        /// Optional substring matching profile name or host
        query: Option<String>,
    },
    /// Disconnect active VPN session
    Down,
    /// Toggle VPN connection on/off (great for Hyprland keybinds & Waybar)
    Toggle,
    /// Show daemon & connection status
    Status {
        /// Output Waybar-compatible JSON
        #[arg(long)]
        waybar: bool,
    },
    /// List saved profiles
    List,
    /// Import VPN URI(s) or base64 subscription text
    Import {
        /// URI string (if omitted, reads from Wayland/X11 clipboard)
        uri: Option<String>,
    },
    /// TCP-ping all saved profiles and update latencies
    Ping,
    /// Manage subscriptions
    Sub {
        #[command(subcommand)]
        action: SubAction,
    },
    /// Show recent sing-box logs from omavpnd
    Logs {
        #[arg(short = 'n', long, default_value_t = 100)]
        lines: usize,
    },
    /// Internal JSON RPC endpoint for the omarchy-shell QML overlay plugin
    #[command(hide = true)]
    ShellApi {
        action: String,
        arg: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
enum SubAction {
    /// Add a new subscription
    Add {
        name: String,
        url: String,
        /// Optional custom User-Agent header for this subscription
        #[arg(long)]
        user_agent: Option<String>,
    },
    /// Update all enabled subscriptions
    Update,
    /// List subscriptions
    List,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let storage = Storage::open_default()?;
    let client = DaemonClient::new(cli.socket);

    match cli.command.unwrap_or(Commands::Tui) {
        Commands::Tui => tui::run(storage, client).await,
        Commands::Up { query } => cmd_up(&storage, &client, query.as_deref()).await,
        Commands::Down => {
            client.stop().await?;
            println!("Disconnected.");
            Ok(())
        }
        Commands::Toggle => {
            let status = client.status().await?;
            if status.running {
                client.stop().await?;
                println!("Disconnected.");
            } else {
                cmd_up(&storage, &client, None).await?;
            }
            Ok(())
        }
        Commands::Status { waybar } => cmd_status(&client, waybar).await,
        Commands::List => cmd_list(&storage),
        Commands::Import { uri } => cmd_import(&storage, uri.as_deref()),
        Commands::Ping => cmd_ping(&storage).await,
        Commands::Sub { action } => cmd_sub(&storage, action).await,
        Commands::Logs { lines } => {
            let out = client.logs(lines).await?;
            for line in out {
                println!("{line}");
            }
            Ok(())
        }
        Commands::ShellApi { action, arg } => {
            cmd_shell_api(&storage, &client, &action, arg.as_deref()).await
        }
    }
}

async fn cmd_shell_api(
    storage: &Storage,
    client: &DaemonClient,
    action: &str,
    arg: Option<&str>,
) -> Result<()> {
    let mut message = String::new();

    match action {
        "state" => {}
        "toggle" => {
            let st = client.status().await.unwrap_or_default();
            if st.running {
                match client.stop().await {
                    Ok(_) => message = "VPN отключён".to_string(),
                    Err(e) => message = format!("Ошибка отключения: {e}"),
                }
            } else {
                let profiles = storage.load_profiles().unwrap_or_default();
                let mut settings = storage.load_settings().unwrap_or_default();
                if let Some(p) =
                    find_target_profile(&profiles, settings.selected_profile_id.as_deref(), None)
                {
                    settings.selected_profile_id = Some(p.id.clone());
                    let _ = storage.save_settings(&settings);
                    match client.start(&p, &settings).await {
                        Ok(_) => message = format!("Подключено: {}", p.display_name()),
                        Err(e) => message = format!("Ошибка подключения: {e}"),
                    }
                } else {
                    message = "Нет серверов — добавьте подписку или ссылку".to_string();
                }
            }
        }
        "connect" => {
            let profiles = storage.load_profiles().unwrap_or_default();
            let mut settings = storage.load_settings().unwrap_or_default();
            let target = arg
                .and_then(|id| profiles.iter().find(|p| p.id == id).cloned())
                .or_else(|| {
                    find_target_profile(&profiles, settings.selected_profile_id.as_deref(), arg)
                });
            if let Some(p) = target {
                settings.selected_profile_id = Some(p.id.clone());
                let _ = storage.save_settings(&settings);
                match client.start(&p, &settings).await {
                    Ok(_) => message = format!("Подключено: {}", p.display_name()),
                    Err(e) => message = format!("Ошибка подключения: {e}"),
                }
            } else {
                message = "Сервер не найден".to_string();
            }
        }
        "select" => {
            if let Some(id) = arg {
                let profiles = storage.load_profiles().unwrap_or_default();
                let mut settings = storage.load_settings().unwrap_or_default();
                if let Some(p) = profiles.iter().find(|p| p.id == id) {
                    settings.selected_profile_id = Some(p.id.clone());
                    let _ = storage.save_settings(&settings);
                    message = format!("Выбран: {}", p.display_name());
                }
            }
        }
        "select-delta" => {
            let delta: isize = arg.and_then(|s| s.parse().ok()).unwrap_or(1);
            let profiles = storage.load_profiles().unwrap_or_default();
            let mut settings = storage.load_settings().unwrap_or_default();
            if !profiles.is_empty() {
                let cur = settings
                    .selected_profile_id
                    .as_deref()
                    .and_then(|id| profiles.iter().position(|p| p.id == id))
                    .unwrap_or(0) as isize;
                let len = profiles.len() as isize;
                let next = ((cur + delta) % len + len) % len;
                let p = &profiles[next as usize];
                settings.selected_profile_id = Some(p.id.clone());
                let _ = storage.save_settings(&settings);
                message = format!("Выбран: {}", p.display_name());
            }
        }
        "ping" => {
            let mut profiles = storage.load_profiles().unwrap_or_default();
            if profiles.is_empty() {
                message = "Список серверов пуст".to_string();
            } else {
                let results = ping::ping_all(&profiles, 16, 2000).await;
                for (id, ms) in results {
                    if let Some(p) = profiles.iter_mut().find(|x| x.id == id) {
                        p.latency_ms = Some(ms);
                    }
                }
                let _ = storage.save_profiles(&profiles);
                message = "Пинг всех серверов обновлён".to_string();
            }
        }
        "sort" => {
            let mut profiles = storage.load_profiles().unwrap_or_default();
            profiles.sort_by_key(|p| match p.latency_ms {
                Some(ms) if ms >= 0 => ms,
                _ => i64::MAX,
            });
            if let Some(first) = profiles.first() {
                let mut settings = storage.load_settings().unwrap_or_default();
                settings.selected_profile_id = Some(first.id.clone());
                let _ = storage.save_settings(&settings);
            }
            let _ = storage.save_profiles(&profiles);
            message = "Серверы отсортированы по пингу".to_string();
        }
        "cycle-mode" => {
            let mut settings = storage.load_settings().unwrap_or_default();
            settings.mode = settings.mode.toggle();
            let _ = storage.save_settings(&settings);
            message = format!("Режим: {}", settings.mode.as_str());
        }
        "cycle-engine" => {
            let mut settings = storage.load_settings().unwrap_or_default();
            settings.engine = settings.engine.next();
            let _ = storage.save_settings(&settings);
            message = format!("Ядро: {}", settings.engine.as_str());
        }
        "cycle-routing" => {
            let mut settings = storage.load_settings().unwrap_or_default();
            settings.routing = settings.routing.toggle();
            let _ = storage.save_settings(&settings);
            message = format!("Маршрутизация: {}", settings.routing.as_str());
        }
        "toggle-ipv6" => {
            let mut settings = storage.load_settings().unwrap_or_default();
            settings.ipv6_enabled = !settings.ipv6_enabled;
            let _ = storage.save_settings(&settings);
            message = format!(
                "IPv6: {}",
                if settings.ipv6_enabled {
                    "Включён"
                } else {
                    "Выключен"
                }
            );
        }
        "import" | "import-clipboard" => {
            let raw = if action == "import-clipboard" {
                clipboard::read_clipboard().unwrap_or_default()
            } else {
                arg.unwrap_or_default().to_string()
            };
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                message = "Буфер обмена или ввод пуст".to_string();
            } else if let Some(sub_url) = subscription::extract_subscription_url(trimmed) {
                let name = sub_url
                    .split("://")
                    .nth(1)
                    .and_then(|s| s.split('/').next())
                    .unwrap_or("Subscription")
                    .to_string();
                let mut sub = Subscription::new(name.clone(), sub_url);
                match subscription::fetch_subscription(&sub).await {
                    Ok(new_profiles) if !new_profiles.is_empty() => {
                        let count = new_profiles.len();
                        sub.last_updated = Some(Utc::now());
                        let mut subs = storage.load_subscriptions().unwrap_or_default();
                        let mut profiles = storage.load_profiles().unwrap_or_default();
                        let first_id = new_profiles.first().map(|p| p.id.clone());
                        subs.push(sub);
                        profiles.extend(new_profiles);
                        let _ = storage.save_subscriptions(&subs);
                        let _ = storage.save_profiles(&profiles);
                        if let Some(fid) = first_id {
                            let mut settings = storage.load_settings().unwrap_or_default();
                            settings.selected_profile_id = Some(fid);
                            let _ = storage.save_settings(&settings);
                        }
                        message = format!("Загружено {count} серверов из '{name}'");
                    }
                    Ok(_) => message = "Подписка пуста".to_string(),
                    Err(e) => message = format!("Ошибка подписки: {e}"),
                }
            } else {
                let imported = parser::parse_batch(trimmed);
                if imported.is_empty() {
                    message = "Не найдено поддерживаемых VPN-ссылок".to_string();
                } else {
                    let count = imported.len();
                    let first_id = imported.first().map(|p| p.id.clone());
                    let mut profiles = storage.load_profiles().unwrap_or_default();
                    profiles.extend(imported);
                    let _ = storage.save_profiles(&profiles);
                    if let Some(fid) = first_id {
                        let mut settings = storage.load_settings().unwrap_or_default();
                        settings.selected_profile_id = Some(fid);
                        let _ = storage.save_settings(&settings);
                    }
                    message = format!("Импортировано серверов: {count}");
                }
            }
        }
        "update-subs" => {
            let mut subs = storage.load_subscriptions().unwrap_or_default();
            let mut profiles = storage.load_profiles().unwrap_or_default();
            if subs.is_empty() {
                message = "Нет добавленных подписок".to_string();
            } else {
                let mut total = 0usize;
                for sub in &mut subs {
                    if !sub.enabled {
                        continue;
                    }
                    if let Ok(new_profiles) = subscription::fetch_subscription(sub).await {
                        profiles
                            .retain(|p| p.subscription_id.as_deref() != Some(sub.id.as_str()));
                        total += new_profiles.len();
                        profiles.extend(new_profiles);
                        sub.last_updated = Some(Utc::now());
                    }
                }
                let _ = storage.save_subscriptions(&subs);
                let _ = storage.save_profiles(&profiles);
                message = format!("Подписки обновлены ({total} серверов)");
            }
        }
        "delete-profile" => {
            if let Some(id) = arg {
                let mut profiles = storage.load_profiles().unwrap_or_default();
                let before = profiles.len();
                profiles.retain(|p| p.id != id);
                if profiles.len() != before {
                    let _ = storage.save_profiles(&profiles);
                    message = "Сервер удалён".to_string();
                }
            }
        }
        "delete-sub" => {
            if let Some(id) = arg {
                let mut subs = storage.load_subscriptions().unwrap_or_default();
                let mut profiles = storage.load_profiles().unwrap_or_default();
                subs.retain(|s| s.id != id);
                profiles.retain(|p| p.subscription_id.as_deref() != Some(id));
                let _ = storage.save_subscriptions(&subs);
                let _ = storage.save_profiles(&profiles);
                message = "Подписка удалена".to_string();
            }
        }
        _ => {}
    }

    let profiles = storage.load_profiles().unwrap_or_default();
    let subs = storage.load_subscriptions().unwrap_or_default();
    let settings = storage.load_settings().unwrap_or_default();
    let (daemon_status, reachable) = match client.status().await {
        Ok(st) => (st, true),
        Err(_) => (DaemonStatus::default(), false),
    };
    let logs = if reachable {
        client.logs(80).await.unwrap_or_default()
    } else {
        Vec::new()
    };

    let selected_id = settings
        .selected_profile_id
        .clone()
        .or_else(|| profiles.first().map(|p| p.id.clone()));

    let selected_profile = selected_id
        .as_deref()
        .and_then(|id| profiles.iter().find(|p| p.id == id))
        .or_else(|| profiles.first());

    let profiles_json: Vec<_> = profiles
        .iter()
        .map(|p| {
            let active = daemon_status.running
                && daemon_status.active_profile_id.as_deref() == Some(p.id.as_str());
            let selected = selected_profile.map(|sp| sp.id == p.id).unwrap_or(false);
            json!({
                "id": p.id,
                "name": p.display_name(),
                "protocol": p.protocol.as_str(),
                "endpoint": format!("{}:{}", p.server, p.port),
                "latency_ms": p.latency_ms.unwrap_or(-999),
                "active": active,
                "selected": selected,
            })
        })
        .collect();

    let subs_json: Vec<_> = subs
        .iter()
        .map(|s| {
            let updated = s
                .last_updated
                .map(|dt| dt.format("%Y-%m-%d %H:%M").to_string())
                .unwrap_or_else(|| "никогда".to_string());
            json!({
                "id": s.id,
                "name": s.name,
                "url": s.url,
                "updated": updated,
            })
        })
        .collect();

    let started_at_epoch = daemon_status
        .started_at
        .map(|dt| dt.timestamp())
        .unwrap_or(0);

    let out = json!({
        "reachable": reachable,
        "running": daemon_status.running,
        "active_profile_id": daemon_status.active_profile_id.unwrap_or_default(),
        "active_profile_name": daemon_status.active_profile_name.unwrap_or_default(),
        "active_engine": daemon_status.engine.unwrap_or_default(),
        "started_at_epoch": started_at_epoch,
        "selected_profile_id": selected_profile.map(|p| p.id.clone()).unwrap_or_default(),
        "selected_profile_name": selected_profile.map(|p| p.display_name().to_string()).unwrap_or_default(),
        "selected_profile_proto": selected_profile.map(|p| p.protocol.as_str().to_string()).unwrap_or_default(),
        "selected_profile_ping": selected_profile.and_then(|p| p.latency_ms).unwrap_or(-999),
        "mode": settings.mode.as_str(),
        "engine": settings.engine.as_str(),
        "routing": settings.routing.as_str(),
        "ipv6_enabled": settings.ipv6_enabled,
        "tun_interface": format!("{} (MTU {})", settings.tun_interface, settings.tun_mtu),
        "mixed_port": settings.mixed_port,
        "remote_dns": settings.remote_dns,
        "message": message,
        "profiles": profiles_json,
        "subscriptions": subs_json,
        "logs": logs,
    });

    println!("{out}");
    Ok(())
}

fn find_target_profile(
    profiles: &[Profile],
    selected_id: Option<&str>,
    query: Option<&str>,
) -> Option<Profile> {
    if let Some(q) = query {
        if let Ok(idx) = q.trim().parse::<usize>() {
            if idx >= 1 && idx <= profiles.len() {
                return Some(profiles[idx - 1].clone());
            }
        }

        let ql = q.to_ascii_lowercase();
        if let Some(p) = profiles.iter().find(|p| {
            p.remarks.to_ascii_lowercase().contains(&ql)
                || p.server.to_ascii_lowercase().contains(&ql)
        }) {
            return Some(p.clone());
        }
    }

    if let Some(id) = selected_id {
        if let Some(p) = profiles.iter().find(|p| p.id == id) {
            return Some(p.clone());
        }
    }

    profiles.first().cloned()
}

async fn cmd_up(storage: &Storage, client: &DaemonClient, query: Option<&str>) -> Result<()> {
    let profiles = storage.load_profiles()?;
    let mut settings = storage.load_settings()?;

    let Some(profile) =
        find_target_profile(&profiles, settings.selected_profile_id.as_deref(), query)
    else {
        bail!("no profiles found — run `omavpn import <uri>` or `omavpn sub add ...` first");
    };

    settings.selected_profile_id = Some(profile.id.clone());
    storage.save_settings(&settings)?;

    let status = client.start(&profile, &settings).await?;
    println!(
        "Connected: {} ({}) [pid={:?}]",
        profile.display_name(),
        settings.mode.as_str(),
        status.pid
    );
    Ok(())
}

async fn cmd_status(client: &DaemonClient, waybar: bool) -> Result<()> {
    match client.status().await {
        Ok(st) if waybar => {
            let payload = if st.running {
                let name = st.active_profile_name.as_deref().unwrap_or("VPN");
                let mode = st.mode.map(|m| m.as_str()).unwrap_or("TUN");
                json!({
                    "text": format!("󰖂 {name}"),
                    "tooltip": format!("omavpn: Connected\nServer: {name}\nMode: {mode}"),
                    "class": "connected"
                })
            } else {
                json!({
                    "text": "󰖂",
                    "tooltip": "omavpn: Disconnected (click to toggle)",
                    "class": "disconnected"
                })
            };
            println!("{payload}");
            Ok(())
        }
        Ok(st) => {
            if st.running {
                println!(
                    "Status : CONNECTED\nServer : {}\nMode   : {}\nPID    : {:?}",
                    st.active_profile_name.as_deref().unwrap_or("unknown"),
                    st.mode.map(|m| m.as_str()).unwrap_or("unknown"),
                    st.pid
                );
            } else {
                println!("Status : DISCONNECTED");
                if let Some(err) = st.last_error {
                    println!("Error  : {err}");
                }
            }
            Ok(())
        }
        Err(err) if waybar => {
            let payload = json!({
                "text": "󰖂 !",
                "tooltip": format!("omavpnd offline: {err}"),
                "class": "offline"
            });
            println!("{payload}");
            Ok(())
        }
        Err(err) => Err(err),
    }
}

fn cmd_list(storage: &Storage) -> Result<()> {
    let profiles = storage.load_profiles()?;
    let settings = storage.load_settings()?;
    if profiles.is_empty() {
        println!("No profiles saved.");
        return Ok(());
    }

    for (i, p) in profiles.iter().enumerate() {
        let sel = if settings.selected_profile_id.as_deref() == Some(p.id.as_str()) {
            "*"
        } else {
            " "
        };
        let ping = match p.latency_ms {
            Some(ms) if ms >= 0 => format!("{ms}ms"),
            Some(_) => "timeout".to_string(),
            None => "-".to_string(),
        };
        println!(
            "{sel} {:>2}. [{}] {:<28} {}:{} ({ping})",
            i + 1,
            p.protocol.as_str(),
            p.display_name(),
            p.server,
            p.port
        );
    }
    Ok(())
}

fn cmd_import(storage: &Storage, uri: Option<&str>) -> Result<()> {
    let raw = match uri {
        Some(s) => s.to_string(),
        None => clipboard::read_clipboard()?,
    };
    let imported = parser::parse_batch(&raw);
    if imported.is_empty() {
        bail!("no valid VPN URIs found in input");
    }
    let count = imported.len();
    let mut profiles = storage.load_profiles()?;
    profiles.extend(imported);
    storage.save_profiles(&profiles)?;
    println!("Imported {count} profile(s).");
    Ok(())
}

async fn cmd_ping(storage: &Storage) -> Result<()> {
    let mut profiles = storage.load_profiles()?;
    if profiles.is_empty() {
        println!("No profiles to ping.");
        return Ok(());
    }
    let results = ping::ping_all(&profiles, 16, 2000).await;
    for (id, ms) in results {
        if let Some(p) = profiles.iter_mut().find(|x| x.id == id) {
            p.latency_ms = Some(ms);
        }
    }
    storage.save_profiles(&profiles)?;
    cmd_list(storage)
}

async fn cmd_sub(storage: &Storage, action: SubAction) -> Result<()> {
    match action {
        SubAction::Add {
            name,
            url,
            user_agent,
        } => {
            let Some(clean_url) = subscription::extract_subscription_url(&url) else {
                bail!("invalid subscription URL (expected http(s):// or happ://add/https://...)");
            };
            let mut subs = storage.load_subscriptions()?;
            let mut sub = Subscription::new(name.clone(), clean_url);
            sub.user_agent = user_agent;
            subs.push(sub);
            storage.save_subscriptions(&subs)?;
            println!("Added subscription '{name}'. Run `omavpn sub update` to fetch servers.");
            Ok(())
        }
        SubAction::List => {
            let subs = storage.load_subscriptions()?;
            if subs.is_empty() {
                println!("No subscriptions saved.");
                return Ok(());
            }
            for sub in subs {
                println!("{} — {}", sub.name, sub.url);
            }
            Ok(())
        }
        SubAction::Update => {
            let mut subs = storage.load_subscriptions()?;
            let mut profiles = storage.load_profiles()?;
            for sub in &mut subs {
                if !sub.enabled {
                    continue;
                }
                match subscription::fetch_subscription(sub).await {
                    Ok(new_profiles) => {
                        profiles.retain(|p| p.subscription_id.as_deref() != Some(sub.id.as_str()));
                        println!("Updated '{}': {} server(s)", sub.name, new_profiles.len());
                        profiles.extend(new_profiles);
                        sub.last_updated = Some(Utc::now());
                    }
                    Err(err) => {
                        eprintln!("Failed '{}': {err}", sub.name);
                    }
                }
            }
            storage.save_subscriptions(&subs)?;
            storage.save_profiles(&profiles)?;
            Ok(())
        }
    }
}
