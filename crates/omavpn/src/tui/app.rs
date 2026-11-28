use chrono::Utc;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use omavpn_core::models::{AppSettings, DaemonStatus, Profile, Subscription};
use omavpn_core::{parser, ping, storage::Storage, subscription};
use ratatui::layout::{Position, Rect};

use crate::client::DaemonClient;
use crate::clipboard;
use crate::tui::theme::Theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Home,
    Servers,
    Subscriptions,
    Logs,
    Settings,
}

impl Tab {
    pub const ALL: [Tab; 5] = [
        Tab::Home,
        Tab::Servers,
        Tab::Subscriptions,
        Tab::Logs,
        Tab::Settings,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Tab::Home => " 1 Главная ",
            Tab::Servers => " 2 Серверы ",
            Tab::Subscriptions => " 3 Подписки ",
            Tab::Logs => " 4 Логи ",
            Tab::Settings => " 5 Настройки ",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Tab::Home => Tab::Servers,
            Tab::Servers => Tab::Subscriptions,
            Tab::Subscriptions => Tab::Logs,
            Tab::Logs => Tab::Settings,
            Tab::Settings => Tab::Home,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            Tab::Home => Tab::Settings,
            Tab::Servers => Tab::Home,
            Tab::Subscriptions => Tab::Servers,
            Tab::Logs => Tab::Subscriptions,
            Tab::Settings => Tab::Logs,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputMode {
    Normal,
    Search,
    AddLink,
    AddSubName,
    AddSubUrl { name: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickAction {
    Ping,
    AddLink,
    ToggleMode,
    CycleEngine,
    AddSubscription,
    UpdateSubscriptions,
    DeleteSubscription,
    RefreshLogs,
    BottomLogs,
}

#[derive(Debug, Clone)]
pub enum PendingAction {
    ToggleConnection,
    ConnectSelected,
    PingAll,
    UpdateSubscriptions,
    ImportManualLink(String),
}

#[derive(Debug, Default, Clone)]
pub struct UiHitboxes {
    pub connect_button: Option<Rect>,
    pub prev_server_btn: Option<Rect>,
    pub server_card: Option<Rect>,
    pub next_server_btn: Option<Rect>,
    pub quick_actions: Vec<(QuickAction, Rect)>,
    pub tabs: Vec<(Tab, Rect)>,
    pub server_rows: Vec<(usize, Rect)>,
    pub sub_rows: Vec<(usize, Rect)>,
    pub setting_rows: Vec<(usize, Rect)>,
}

impl UiHitboxes {
    pub fn clear(&mut self) {
        self.connect_button = None;
        self.prev_server_btn = None;
        self.server_card = None;
        self.next_server_btn = None;
        self.quick_actions.clear();
        self.tabs.clear();
        self.server_rows.clear();
        self.sub_rows.clear();
        self.setting_rows.clear();
    }
}

pub struct App {
    pub storage: Storage,
    pub client: DaemonClient,
    pub tab: Tab,
    pub input_mode: InputMode,
    pub input_buffer: String,
    pub search_query: String,

    pub profiles: Vec<Profile>,
    pub subscriptions: Vec<Subscription>,
    pub settings: AppSettings,
    pub daemon_status: DaemonStatus,
    pub daemon_reachable: bool,
    pub logs: Vec<String>,

    pub selected_server: usize,
    pub server_scroll_offset: usize,
    pub selected_sub: usize,
    pub selected_setting: usize,
    pub log_scroll: usize,

    pub mouse_pos: Option<(u16, u16)>,
    pub hitboxes: UiHitboxes,
    pub pending_action: Option<PendingAction>,
    pub busy_label: Option<String>,
    pub theme: Theme,

    pub status_message: String,
    pub should_quit: bool,
}

impl App {
    pub async fn new(storage: Storage, client: DaemonClient) -> anyhow::Result<Self> {
        let profiles = storage.load_profiles()?;
        let subscriptions = storage.load_subscriptions()?;
        let settings = storage.load_settings()?;

        let (daemon_status, daemon_reachable, status_message) = match client.status().await {
            Ok(st) => (
                st,
                true,
                "Готово. Нажмите на кнопку в центре или пробел для управления VPN".to_string(),
            ),
            Err(err) => (
                DaemonStatus::default(),
                false,
                format!("Демон недоступен: {err}"),
            ),
        };

        let selected_server = settings
            .selected_profile_id
            .as_deref()
            .and_then(|id| profiles.iter().position(|p| p.id == id))
            .unwrap_or(0);

        Ok(Self {
            storage,
            client,
            tab: Tab::Home,
            input_mode: InputMode::Normal,
            input_buffer: String::new(),
            search_query: String::new(),
            profiles,
            subscriptions,
            settings,
            daemon_status,
            daemon_reachable,
            logs: Vec::new(),
            selected_server,
            server_scroll_offset: 0,
            selected_sub: 0,
            selected_setting: 0,
            log_scroll: 0,
            mouse_pos: None,
            hitboxes: UiHitboxes::default(),
            pending_action: None,
            busy_label: None,
            theme: Theme::load(),
            status_message,
            should_quit: false,
        })
    }

    pub fn reload_theme_if_changed(&mut self) {
        if Theme::current_fingerprint() != self.theme.fingerprint {
            self.theme = Theme::load();
        }
    }

    pub fn force_reload_theme(&mut self) {
        self.theme = Theme::load();
        self.status_message = format!("Тема Omarchy обновлена: {}", self.theme.name);
    }

    pub fn is_hovered(&self, rect: Rect) -> bool {
        if self.input_mode != InputMode::Normal {
            return false;
        }
        if let Some((col, row)) = self.mouse_pos {
            rect.contains(Position::new(col, row))
        } else {
            false
        }
    }

    pub fn filtered_profiles(&self) -> Vec<(usize, &Profile)> {
        let q = self.search_query.trim().to_ascii_lowercase();
        self.profiles
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                if q.is_empty() {
                    true
                } else {
                    p.remarks.to_lowercase().contains(&q)
                        || p.server.to_ascii_lowercase().contains(&q)
                        || p.protocol.as_str().to_ascii_lowercase().contains(&q)
                }
            })
            .collect()
    }

    pub fn current_selected_profile(&self) -> Option<&Profile> {
        let filtered = self.filtered_profiles();
        filtered
            .get(self.selected_server)
            .map(|(_, p)| *p)
            .or_else(|| self.profiles.first())
    }

    pub fn uptime_formatted(&self) -> Option<String> {
        if !self.daemon_status.running {
            return None;
        }
        let started = self.daemon_status.started_at?;
        let secs = (Utc::now() - started).num_seconds().max(0);
        let h = secs / 3600;
        let m = (secs % 3600) / 60;
        let s = secs % 60;
        Some(format!("{h:02}:{m:02}:{s:02}"))
    }

    pub async fn refresh_daemon(&mut self) {
        match self.client.status().await {
            Ok(st) => {
                self.daemon_status = st;
                self.daemon_reachable = true;
            }
            Err(_) => {
                self.daemon_status = DaemonStatus::default();
                self.daemon_reachable = false;
            }
        }

        if self.tab == Tab::Logs && self.daemon_reachable {
            if let Ok(lines) = self.client.logs(300).await {
                self.logs = lines;
            }
        }
    }

    pub async fn execute_pending(&mut self, action: PendingAction) {
        match action {
            PendingAction::ToggleConnection => self.toggle_connection().await,
            PendingAction::ConnectSelected => self.connect_selected().await,
            PendingAction::PingAll => self.ping_all_profiles().await,
            PendingAction::UpdateSubscriptions => self.update_subscriptions().await,
            PendingAction::ImportManualLink(raw) => self.import_manual_link(&raw).await,
        }
    }

    pub fn queue_toggle_connection(&mut self) {
        if self.daemon_status.running {
            self.busy_label = Some("Отключение туннеля...".to_string());
        } else {
            self.busy_label = Some("Запуск туннеля...".to_string());
        }
        self.pending_action = Some(PendingAction::ToggleConnection);
    }

    pub fn queue_connect_selected(&mut self) {
        self.busy_label = Some("Подключение к выбранному серверу...".to_string());
        self.pending_action = Some(PendingAction::ConnectSelected);
    }

    pub fn queue_ping_all(&mut self) {
        self.busy_label = Some("Измеряем пинг до серверов...".to_string());
        self.pending_action = Some(PendingAction::PingAll);
    }

    pub fn queue_update_subs(&mut self) {
        self.busy_label = Some("Обновляем подписки...".to_string());
        self.pending_action = Some(PendingAction::UpdateSubscriptions);
    }

    pub async fn handle_mouse(&mut self, mouse: MouseEvent) {
        let pos = Position::new(mouse.column, mouse.row);
        self.mouse_pos = Some((mouse.column, mouse.row));

        if self.input_mode != InputMode::Normal {
            return;
        }

        match mouse.kind {
            MouseEventKind::Moved | MouseEventKind::Drag(_) | MouseEventKind::Up(_) => {}
            MouseEventKind::ScrollDown => self.scroll_down(),
            MouseEventKind::ScrollUp => self.scroll_up(),
            MouseEventKind::Down(MouseButton::Left) => {
                // 1. Check top navigation tabs
                if let Some((tab, _)) = self
                    .hitboxes
                    .tabs
                    .iter()
                    .find(|(_, rect)| rect.contains(pos))
                    .copied()
                {
                    self.tab = tab;
                    if tab == Tab::Logs {
                        self.refresh_daemon().await;
                    }
                    return;
                }

                // 2. Check big centered Connect / Disconnect button
                if let Some(btn_rect) = self.hitboxes.connect_button {
                    if btn_rect.contains(pos) {
                        if self.profiles.is_empty() && !self.daemon_status.running {
                            self.input_buffer.clear();
                            self.input_mode = InputMode::AddLink;
                            self.status_message =
                                "Добавьте ссылку на подписку или ключ для первого подключения"
                                    .to_string();
                        } else {
                            self.queue_toggle_connection();
                        }
                        return;
                    }
                }

                // 3. Check Home server selector controls
                if let Some(prev_rect) = self.hitboxes.prev_server_btn {
                    if prev_rect.contains(pos) {
                        self.select_prev_server();
                        return;
                    }
                }
                if let Some(next_rect) = self.hitboxes.next_server_btn {
                    if next_rect.contains(pos) {
                        self.select_next_server();
                        return;
                    }
                }
                if let Some(card_rect) = self.hitboxes.server_card {
                    if card_rect.contains(pos) {
                        if self.profiles.is_empty() {
                            self.input_buffer.clear();
                            self.input_mode = InputMode::AddLink;
                        } else {
                            self.tab = Tab::Servers;
                        }
                        return;
                    }
                }

                // 4. Check quick action chips
                if let Some((qa, _)) = self
                    .hitboxes
                    .quick_actions
                    .iter()
                    .find(|(_, rect)| rect.contains(pos))
                    .copied()
                {
                    self.trigger_quick_action(qa).await;
                    return;
                }

                // 5. Check tab-specific list/table rows
                match self.tab {
                    Tab::Servers => {
                        if let Some((row_idx, _)) = self
                            .hitboxes
                            .server_rows
                            .iter()
                            .find(|(_, rect)| rect.contains(pos))
                            .copied()
                        {
                            if self.selected_server == row_idx {
                                self.queue_connect_selected();
                            } else {
                                self.selected_server = row_idx;
                                self.sync_selected_profile_setting();
                                if let Some(p) = self.current_selected_profile() {
                                    self.status_message = format!(
                                        "Выбран: {} — нажмите ещё раз или Enter для подключения",
                                        p.display_name()
                                    );
                                }
                            }
                        }
                    }
                    Tab::Subscriptions => {
                        if let Some((row_idx, _)) = self
                            .hitboxes
                            .sub_rows
                            .iter()
                            .find(|(_, rect)| rect.contains(pos))
                            .copied()
                        {
                            self.selected_sub = row_idx;
                        }
                    }
                    Tab::Settings => {
                        if let Some((row_idx, _)) = self
                            .hitboxes
                            .setting_rows
                            .iter()
                            .find(|(_, rect)| rect.contains(pos))
                            .copied()
                        {
                            self.selected_setting = row_idx;
                            self.activate_selected_setting().await;
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    async fn trigger_quick_action(&mut self, qa: QuickAction) {
        match qa {
            QuickAction::Ping => self.queue_ping_all(),
            QuickAction::AddLink => {
                self.input_buffer.clear();
                self.input_mode = InputMode::AddLink;
            }
            QuickAction::ToggleMode => self.toggle_mode().await,
            QuickAction::CycleEngine => self.toggle_engine(),
            QuickAction::AddSubscription => {
                self.input_buffer.clear();
                self.input_mode = InputMode::AddSubName;
            }
            QuickAction::UpdateSubscriptions => self.queue_update_subs(),
            QuickAction::DeleteSubscription => self.delete_selected_subscription(),
            QuickAction::RefreshLogs => self.refresh_daemon().await,
            QuickAction::BottomLogs => {
                self.log_scroll = self.logs.len().saturating_sub(1);
            }
        }
    }

    fn scroll_down(&mut self) {
        match self.tab {
            Tab::Home | Tab::Servers => self.select_next_server(),
            Tab::Subscriptions => {
                let len = self.subscriptions.len();
                if len > 0 {
                    self.selected_sub = (self.selected_sub + 1).min(len - 1);
                }
            }
            Tab::Logs => {
                self.log_scroll = self.log_scroll.saturating_add(3);
            }
            Tab::Settings => {
                const SETTINGS_COUNT: usize = 4;
                self.selected_setting = (self.selected_setting + 1).min(SETTINGS_COUNT - 1);
            }
        }
    }

    fn scroll_up(&mut self) {
        match self.tab {
            Tab::Home | Tab::Servers => self.select_prev_server(),
            Tab::Subscriptions => {
                self.selected_sub = self.selected_sub.saturating_sub(1);
            }
            Tab::Logs => {
                self.log_scroll = self.log_scroll.saturating_sub(3);
            }
            Tab::Settings => {
                self.selected_setting = self.selected_setting.saturating_sub(1);
            }
        }
    }

    pub fn select_next_server(&mut self) {
        let len = self.filtered_profiles().len();
        if len > 0 {
            self.selected_server = (self.selected_server + 1) % len;
            self.sync_selected_profile_setting();
        }
    }

    pub fn select_prev_server(&mut self) {
        let len = self.filtered_profiles().len();
        if len > 0 {
            self.selected_server = if self.selected_server == 0 {
                len - 1
            } else {
                self.selected_server - 1
            };
            self.sync_selected_profile_setting();
        }
    }

    fn sync_selected_profile_setting(&mut self) {
        if let Some(id) = self.current_selected_profile().map(|p| p.id.clone()) {
            self.settings.selected_profile_id = Some(id);
            let _ = self.storage.save_settings(&self.settings);
        }
    }

    pub async fn handle_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.should_quit = true;
            return;
        }

        match self.input_mode.clone() {
            InputMode::Normal => self.handle_normal_key(key.code).await,
            InputMode::Search => self.handle_search_key(key),
            InputMode::AddLink => self.handle_add_link_key(key),
            InputMode::AddSubName => self.handle_add_sub_name_key(key),
            InputMode::AddSubUrl { name } => self.handle_add_sub_url_key(key, name),
        }
    }

    pub fn handle_paste(&mut self, text: String) {
        if self.input_mode != InputMode::Normal {
            let cleaned = text.replace(['\r', '\n'], "");
            self.input_buffer.push_str(&cleaned);
        }
    }

    async fn handle_normal_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char('q') => self.should_quit = true,
            KeyCode::Tab => {
                self.tab = self.tab.next();
                self.refresh_daemon().await;
            }
            KeyCode::BackTab => {
                self.tab = self.tab.prev();
                self.refresh_daemon().await;
            }
            KeyCode::Char('1') => self.tab = Tab::Home,
            KeyCode::Char('2') => self.tab = Tab::Servers,
            KeyCode::Char('3') => self.tab = Tab::Subscriptions,
            KeyCode::Char('4') => {
                self.tab = Tab::Logs;
                self.refresh_daemon().await;
            }
            KeyCode::Char('5') => self.tab = Tab::Settings,
            KeyCode::Char(' ') => self.queue_toggle_connection(),
            KeyCode::Char('m') => self.toggle_mode().await,
            KeyCode::Char('r') => self.toggle_routing().await,
            KeyCode::Char('c') => self.toggle_engine(),
            _ => match self.tab {
                Tab::Home => self.handle_home_key(code),
                Tab::Servers => self.handle_servers_key(code),
                Tab::Subscriptions => self.handle_subs_key(code),
                Tab::Logs => self.handle_logs_key(code).await,
                Tab::Settings => self.handle_settings_key(code).await,
            },
        }
    }

    fn handle_home_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Enter => self.queue_toggle_connection(),
            KeyCode::Down | KeyCode::Right | KeyCode::Char('j') | KeyCode::Char('l') => {
                self.select_next_server();
            }
            KeyCode::Up | KeyCode::Left | KeyCode::Char('k') | KeyCode::Char('h') => {
                self.select_prev_server();
            }
            KeyCode::Char('a') => {
                self.input_buffer.clear();
                self.input_mode = InputMode::AddLink;
            }
            KeyCode::Char('i') => self.import_from_clipboard(),
            KeyCode::Char('p') => self.queue_ping_all(),
            KeyCode::Char('s') => self.sort_by_latency(),
            KeyCode::Char('/') => {
                self.tab = Tab::Servers;
                self.input_buffer = self.search_query.clone();
                self.input_mode = InputMode::Search;
            }
            _ => {}
        }
    }

    fn handle_servers_key(&mut self, code: KeyCode) {
        let len = self.filtered_profiles().len();
        match code {
            KeyCode::Down | KeyCode::Char('j') => {
                if len > 0 {
                    self.selected_server = (self.selected_server + 1).min(len - 1);
                    self.sync_selected_profile_setting();
                }
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.selected_server = self.selected_server.saturating_sub(1);
                self.sync_selected_profile_setting();
            }
            KeyCode::Char('g') => {
                self.selected_server = 0;
                self.sync_selected_profile_setting();
            }
            KeyCode::Char('G') => {
                if len > 0 {
                    self.selected_server = len - 1;
                    self.sync_selected_profile_setting();
                }
            }
            KeyCode::Enter => self.queue_connect_selected(),
            KeyCode::Char('a') => {
                self.input_buffer.clear();
                self.input_mode = InputMode::AddLink;
            }
            KeyCode::Char('i') => self.import_from_clipboard(),
            KeyCode::Char('p') => self.queue_ping_all(),
            KeyCode::Char('s') => self.sort_by_latency(),
            KeyCode::Char('d') => self.delete_selected_profile(),
            KeyCode::Char('/') => {
                self.input_buffer = self.search_query.clone();
                self.input_mode = InputMode::Search;
            }
            KeyCode::Esc => {
                if !self.search_query.is_empty() {
                    self.search_query.clear();
                    self.selected_server = 0;
                    self.status_message = "Фильтр сброшен".to_string();
                }
            }
            _ => {}
        }
    }

    fn handle_subs_key(&mut self, code: KeyCode) {
        let len = self.subscriptions.len();
        match code {
            KeyCode::Down | KeyCode::Char('j') => {
                if len > 0 {
                    self.selected_sub = (self.selected_sub + 1).min(len - 1);
                }
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.selected_sub = self.selected_sub.saturating_sub(1);
            }
            KeyCode::Char('a') => {
                self.input_buffer.clear();
                self.input_mode = InputMode::AddSubName;
            }
            KeyCode::Char('u') | KeyCode::Enter => self.queue_update_subs(),
            KeyCode::Char('d') => self.delete_selected_subscription(),
            _ => {}
        }
    }

    async fn handle_logs_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Down | KeyCode::Char('j') => {
                self.log_scroll = self.log_scroll.saturating_add(1);
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.log_scroll = self.log_scroll.saturating_sub(1);
            }
            KeyCode::Char('g') => self.log_scroll = 0,
            KeyCode::Char('G') => self.log_scroll = self.logs.len(),
            KeyCode::Char('u') | KeyCode::Enter => self.refresh_daemon().await,
            _ => {}
        }
    }

    async fn handle_settings_key(&mut self, code: KeyCode) {
        const SETTINGS_COUNT: usize = 4;
        match code {
            KeyCode::Down | KeyCode::Char('j') => {
                self.selected_setting = (self.selected_setting + 1).min(SETTINGS_COUNT - 1);
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.selected_setting = self.selected_setting.saturating_sub(1);
            }
            KeyCode::Enter => self.activate_selected_setting().await,
            _ => {}
        }
    }

    async fn activate_selected_setting(&mut self) {
        match self.selected_setting {
            0 => self.toggle_mode().await,
            1 => self.toggle_engine(),
            2 => self.toggle_routing().await,
            3 => {
                self.settings.ipv6_enabled = !self.settings.ipv6_enabled;
                self.save_settings_with_msg("Настройка IPv6 обновлена");
            }
            _ => {}
        }
    }

    fn handle_search_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('v') {
            if let Ok(text) = clipboard::read_clipboard() {
                self.handle_paste(text);
            }
            return;
        }
        match key.code {
            KeyCode::Enter => {
                self.search_query = self.input_buffer.clone();
                self.selected_server = 0;
                self.input_mode = InputMode::Normal;
                self.status_message = format!("Фильтр: '{}'", self.search_query);
            }
            KeyCode::Esc => {
                self.input_mode = InputMode::Normal;
            }
            KeyCode::Backspace => {
                self.input_buffer.pop();
            }
            KeyCode::Char(c) => {
                self.input_buffer.push(c);
            }
            _ => {}
        }
    }

    fn handle_add_link_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('v') {
            if let Ok(text) = clipboard::read_clipboard() {
                self.handle_paste(text);
            }
            return;
        }
        match key.code {
            KeyCode::Enter => {
                let raw = self.input_buffer.trim().to_string();
                self.input_buffer.clear();
                self.input_mode = InputMode::Normal;
                if raw.is_empty() {
                    self.status_message = "Пустой ввод".to_string();
                    return;
                }
                self.busy_label = Some("Импортируем ссылку / подписку...".to_string());
                self.pending_action = Some(PendingAction::ImportManualLink(raw));
            }
            KeyCode::Esc => {
                self.input_buffer.clear();
                self.input_mode = InputMode::Normal;
            }
            KeyCode::Backspace => {
                self.input_buffer.pop();
            }
            KeyCode::Char(c) => {
                self.input_buffer.push(c);
            }
            _ => {}
        }
    }

    async fn import_manual_link(&mut self, raw: &str) {
        if let Some(sub_url) = subscription::extract_subscription_url(raw) {
            let name = sub_url
                .split("://")
                .nth(1)
                .and_then(|s| s.split('/').next())
                .unwrap_or("Subscription")
                .to_string();
            let mut sub = Subscription::new(name.clone(), sub_url);
            self.status_message = format!("Загрузка подписки '{name}'...");
            match subscription::fetch_subscription(&sub).await {
                Ok(new_profiles) => {
                    if new_profiles.is_empty() {
                        self.status_message =
                            "Подписка получена, но поддерживаемых VPN-узлов не найдено".to_string();
                        return;
                    }
                    let count = new_profiles.len();
                    sub.last_updated = Some(Utc::now());
                    self.subscriptions.push(sub);
                    let first_idx = self.profiles.len();
                    self.profiles.extend(new_profiles);
                    let _ = self.storage.save_subscriptions(&self.subscriptions);
                    let _ = self.storage.save_profiles(&self.profiles);
                    self.search_query.clear();
                    self.selected_server = first_idx;
                    self.sync_selected_profile_setting();
                    self.status_message = format!(
                        "Загружено {count} серверов из '{name}'. Нажмите кнопку в центре для старта."
                    );
                }
                Err(err) => {
                    self.status_message = format!("Ошибка подписки: {err}");
                }
            }
            return;
        }

        let imported = parser::parse_batch(raw);
        if imported.is_empty() {
            self.status_message =
                "Неподдерживаемая ссылка. Вставьте vless://, hy2://, happ://add/... или https://".to_string();
            return;
        }
        let count = imported.len();
        let first_idx = self.profiles.len();
        self.profiles.extend(imported);
        if let Err(err) = self.storage.save_profiles(&self.profiles) {
            self.status_message = format!("Ошибка сохранения: {err}");
        } else {
            self.search_query.clear();
            self.selected_server = first_idx;
            self.sync_selected_profile_setting();
            self.status_message =
                format!("Добавлено серверов: {count}. Нажмите кнопку ПОДКЛЮЧИТЬ.");
        }
    }

    fn handle_add_sub_name_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('v') {
            if let Ok(text) = clipboard::read_clipboard() {
                self.handle_paste(text);
            }
            return;
        }
        match key.code {
            KeyCode::Enter => {
                let name = self.input_buffer.trim().to_string();
                if name.is_empty() {
                    self.status_message = "Имя подписки не может быть пустым".to_string();
                    self.input_mode = InputMode::Normal;
                    return;
                }
                self.input_buffer.clear();
                self.input_mode = InputMode::AddSubUrl { name };
            }
            KeyCode::Esc => self.input_mode = InputMode::Normal,
            KeyCode::Backspace => {
                self.input_buffer.pop();
            }
            KeyCode::Char(c) => self.input_buffer.push(c),
            _ => {}
        }
    }

    fn handle_add_sub_url_key(&mut self, key: KeyEvent, name: String) {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('v') {
            if let Ok(text) = clipboard::read_clipboard() {
                self.handle_paste(text);
            }
            return;
        }
        match key.code {
            KeyCode::Enter => {
                let raw_url = self.input_buffer.trim().to_string();
                self.input_buffer.clear();
                self.input_mode = InputMode::Normal;
                let Some(url) = subscription::extract_subscription_url(&raw_url) else {
                    self.status_message =
                        "URL должен начинаться с http(s):// или happ://add/...".to_string();
                    return;
                };
                self.subscriptions.push(Subscription::new(name, url));
                if let Err(err) = self.storage.save_subscriptions(&self.subscriptions) {
                    self.status_message = format!("Ошибка сохранения подписки: {err}");
                } else {
                    self.queue_update_subs();
                }
            }
            KeyCode::Esc => self.input_mode = InputMode::Normal,
            KeyCode::Backspace => {
                self.input_buffer.pop();
            }
            KeyCode::Char(c) => self.input_buffer.push(c),
            _ => {}
        }
    }

    async fn connect_selected(&mut self) {
        let maybe_profile = self.current_selected_profile().cloned();

        let Some(profile) = maybe_profile else {
            self.status_message = "Нет доступных серверов (нажмите 'a' для добавления)".to_string();
            return;
        };

        self.settings.selected_profile_id = Some(profile.id.clone());
        let _ = self.storage.save_settings(&self.settings);

        self.status_message = format!("Подключение к {}...", profile.display_name());
        match self.client.start(&profile, &self.settings).await {
            Ok(st) => {
                self.daemon_status = st;
                self.daemon_reachable = true;
                self.status_message = format!(
                    "Подключено: {} ({})",
                    profile.display_name(),
                    self.settings.mode.as_str()
                );
            }
            Err(err) => {
                self.status_message = format!("Ошибка подключения: {err}");
            }
        }
    }

    async fn toggle_connection(&mut self) {
        if self.daemon_status.running {
            match self.client.stop().await {
                Ok(st) => {
                    self.daemon_status = st;
                    self.daemon_reachable = true;
                    self.status_message = "VPN отключён".to_string();
                }
                Err(err) => {
                    self.status_message = format!("Ошибка отключения: {err}");
                }
            }
        } else {
            self.connect_selected().await;
        }
    }

    async fn toggle_mode(&mut self) {
        self.settings.mode = self.settings.mode.toggle();
        self.save_settings_with_msg(&format!("Режим: {}", self.settings.mode.as_str()));
    }

    async fn toggle_routing(&mut self) {
        self.settings.routing = self.settings.routing.toggle();
        self.save_settings_with_msg(&format!(
            "Маршрутизация: {}",
            self.settings.routing.as_str()
        ));
    }

    fn toggle_engine(&mut self) {
        self.settings.engine = self.settings.engine.next();
        self.save_settings_with_msg(&format!("Прокси-ядро: {}", self.settings.engine.as_str()));
    }

    fn save_settings_with_msg(&mut self, msg: &str) {
        if let Err(err) = self.storage.save_settings(&self.settings) {
            self.status_message = format!("Ошибка сохранения настроек: {err}");
        } else {
            self.status_message = msg.to_string();
        }
    }

    fn import_from_clipboard(&mut self) {
        match clipboard::read_clipboard() {
            Ok(text) => {
                if let Some(url) = subscription::extract_subscription_url(text.trim()) {
                    self.busy_label = Some("Импортируем подписку из буфера...".to_string());
                    self.pending_action = Some(PendingAction::ImportManualLink(url));
                    return;
                }
                let imported = parser::parse_batch(&text);
                if imported.is_empty() {
                    self.status_message = "В буфере обмена не найдено VPN-ссылок".to_string();
                    return;
                }
                let count = imported.len();
                self.profiles.extend(imported);
                match self.storage.save_profiles(&self.profiles) {
                    Ok(()) => {
                        self.status_message =
                            format!("Импортировано серверов из буфера обмена: {count}");
                    }
                    Err(err) => {
                        self.status_message = format!("Ошибка сохранения профилей: {err}");
                    }
                }
            }
            Err(err) => {
                self.status_message = format!("Ошибка буфера обмена: {err}");
            }
        }
    }

    async fn ping_all_profiles(&mut self) {
        if self.profiles.is_empty() {
            self.status_message = "Список серверов пуст".to_string();
            return;
        }
        let results = ping::ping_all(&self.profiles, 16, 2000).await;
        for (id, ms) in results {
            if let Some(p) = self.profiles.iter_mut().find(|x| x.id == id) {
                p.latency_ms = Some(ms);
            }
        }
        let _ = self.storage.save_profiles(&self.profiles);
        self.status_message =
            "Пинг завершён (нажмите 's' для сортировки по задержке)".to_string();
    }

    fn sort_by_latency(&mut self) {
        self.profiles.sort_by_key(|p| match p.latency_ms {
            Some(ms) if ms >= 0 => ms,
            _ => i64::MAX,
        });
        let _ = self.storage.save_profiles(&self.profiles);
        self.selected_server = 0;
        self.sync_selected_profile_setting();
        self.status_message = "Серверы отсортированы по пингу".to_string();
    }

    fn delete_selected_profile(&mut self) {
        let maybe_idx = self
            .filtered_profiles()
            .get(self.selected_server)
            .map(|(idx, _)| *idx);

        if let Some(idx) = maybe_idx {
            let removed = self.profiles.remove(idx);
            let _ = self.storage.save_profiles(&self.profiles);
            let new_len = self.filtered_profiles().len();
            if self.selected_server >= new_len && new_len > 0 {
                self.selected_server = new_len - 1;
            }
            self.sync_selected_profile_setting();
            self.status_message = format!("Удалён '{}'", removed.display_name());
        }
    }

    fn delete_selected_subscription(&mut self) {
        if self.selected_sub < self.subscriptions.len() {
            let sub = self.subscriptions.remove(self.selected_sub);
            self.profiles
                .retain(|p| p.subscription_id.as_deref() != Some(sub.id.as_str()));
            let _ = self.storage.save_subscriptions(&self.subscriptions);
            let _ = self.storage.save_profiles(&self.profiles);
            if self.selected_sub >= self.subscriptions.len() && !self.subscriptions.is_empty() {
                self.selected_sub = self.subscriptions.len() - 1;
            }
            self.status_message = format!("Удалена подписка '{}'", sub.name);
        }
    }

    async fn update_subscriptions(&mut self) {
        if self.subscriptions.is_empty() {
            self.status_message = "Нет подписок (нажмите 'a' для добавления)".to_string();
            return;
        }
        let mut total_imported = 0usize;
        let mut errors = Vec::new();

        for sub in &mut self.subscriptions {
            if !sub.enabled {
                continue;
            }
            match subscription::fetch_subscription(sub).await {
                Ok(new_profiles) => {
                    self.profiles
                        .retain(|p| p.subscription_id.as_deref() != Some(sub.id.as_str()));
                    total_imported += new_profiles.len();
                    self.profiles.extend(new_profiles);
                    sub.last_updated = Some(Utc::now());
                }
                Err(err) => {
                    errors.push(format!("{}: {err}", sub.name));
                }
            }
        }

        let _ = self.storage.save_subscriptions(&self.subscriptions);
        let _ = self.storage.save_profiles(&self.profiles);

        if errors.is_empty() {
            self.status_message = format!("Подписки обновлены: {total_imported} серверов");
        } else {
            self.status_message = format!(
                "Обновлено ({total_imported} ок), ошибки: {}",
                errors.join("; ")
            );
        }
    }
}
