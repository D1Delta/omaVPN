use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Cell, Clear, List, ListItem, Padding, Paragraph, Row, Table,
    TableState, Wrap,
};
use ratatui::Frame;

use crate::tui::app::{App, InputMode, QuickAction, Tab};

const SURFACE_CARD: Color = Color::Rgb(22, 29, 43);
const SURFACE_CARD_HOVER: Color = Color::Rgb(32, 43, 64);
const BORDER_SUBTLE: Color = Color::Rgb(51, 65, 85);
const TEXT_PRIMARY: Color = Color::Rgb(241, 245, 249);
const TEXT_MUTED: Color = Color::Rgb(148, 163, 184);
const ACCENT_CYAN: Color = Color::Rgb(56, 189, 248);
const ACCENT_GREEN: Color = Color::Rgb(52, 211, 153);
const ACCENT_GREEN_BRIGHT: Color = Color::Rgb(110, 231, 183);
const ACCENT_AMBER: Color = Color::Rgb(251, 191, 36);
const ACCENT_RED: Color = Color::Rgb(248, 113, 113);

pub fn draw(frame: &mut Frame, app: &mut App) {
    app.hitboxes.clear();

    let root = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Top bar: Brand + Clickable Tabs + Status Badge
            Constraint::Min(10),   // Main Content Area
            Constraint::Length(2), // Footer: Status Toast + Hints
        ])
        .split(frame.area());

    draw_top_bar(frame, app, root[0]);

    match app.tab {
        Tab::Home => draw_home(frame, app, root[1]),
        Tab::Servers => draw_servers(frame, app, root[1]),
        Tab::Subscriptions => draw_subscriptions(frame, app, root[1]),
        Tab::Logs => draw_logs(frame, app, root[1]),
        Tab::Settings => draw_settings(frame, app, root[1]),
    }

    draw_footer(frame, app, root[2]);

    if app.input_mode != InputMode::Normal {
        draw_input_popup(frame, app);
    }
}

fn draw_top_bar(frame: &mut Frame, app: &mut App, area: Rect) {
    let outer = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(BORDER_SUBTLE));
    let inner = outer.inner(area);
    frame.render_widget(outer, area);

    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length(11), // Logo
            Constraint::Min(20),    // Interactive Tabs
            Constraint::Length(14), // Mini Connection Badge
        ])
        .split(inner);

    // 1. Logo
    let logo = Paragraph::new(Line::from(vec![
        Span::styled(
            " ◈ oma",
            Style::default()
                .fg(ACCENT_CYAN)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            "VPN",
            Style::default()
                .fg(TEXT_PRIMARY)
                .add_modifier(Modifier::BOLD),
        ),
    ]));
    frame.render_widget(logo, cols[0]);

    // 2. Clickable + Hoverable Navigation Tabs
    let compact = cols[1].width < 60;
    let mut x_cursor = cols[1].x;
    let y = cols[1].y;
    let max_x = cols[1].x + cols[1].width;

    for tab in Tab::ALL {
        let label = if compact {
            match tab {
                Tab::Home => " 1 Главная ",
                Tab::Servers => " 2 Серверы ",
                Tab::Subscriptions => " 3 Подп. ",
                Tab::Logs => " 4 Логи ",
                Tab::Settings => " 5 Настр. ",
            }
        } else {
            tab.title()
        };
        let width = label.chars().count() as u16;
        if x_cursor + width > max_x {
            break;
        }
        let tab_rect = Rect::new(x_cursor, y, width, 1);
        let hovered = app.is_hovered(tab_rect);
        let active = app.tab == tab;

        let style = if active {
            Style::default()
                .fg(Color::Black)
                .bg(ACCENT_CYAN)
                .add_modifier(Modifier::BOLD)
        } else if hovered {
            Style::default()
                .fg(TEXT_PRIMARY)
                .bg(SURFACE_CARD_HOVER)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(TEXT_MUTED)
        };

        frame.render_widget(Paragraph::new(Span::styled(label, style)), tab_rect);
        app.hitboxes.tabs.push((tab, tab_rect));
        x_cursor += width + 1;
    }

    // 3. Status pill on the right
    let (dot, label, color) = if !app.daemon_reachable {
        ("✖ ", "ОФФЛАЙН", ACCENT_RED)
    } else if app.daemon_status.running {
        ("● ", "ЗАЩИЩЕНО", ACCENT_GREEN)
    } else {
        ("○ ", "ОТКЛЮЧЕНО", TEXT_MUTED)
    };

    let status_pill = Paragraph::new(Line::from(vec![
        Span::styled(dot, Style::default().fg(color).add_modifier(Modifier::BOLD)),
        Span::styled(
            label,
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        ),
        Span::raw(" "),
    ]))
    .alignment(Alignment::Right);
    frame.render_widget(status_pill, cols[2]);
}

fn draw_home(frame: &mut Frame, app: &mut App, area: Rect) {
    let container = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(BORDER_SUBTLE));
    let inner = container.inner(area);
    frame.render_widget(container, area);

    // Adapt button dimensions cleanly to terminal height while keeping it big & prominent
    let (btn_width, btn_height) = if inner.height >= 19 {
        (46u16.min(inner.width.saturating_sub(4)), 9u16)
    } else if inner.height >= 14 {
        (42u16.min(inner.width.saturating_sub(4)), 7u16)
    } else {
        (36u16.min(inner.width.saturating_sub(2)), 5u16)
    };

    let show_quick_chips = inner.height >= 17;
    let content_total_height = 2 // status + timer above button
        + 1 // spacer
        + btn_height // BIG CENTER BUTTON
        + 1 // spacer
        + 3 // server selector card
        + if show_quick_chips { 4 } else { 0 }; // spacer + quick action chips

    let top_pad = inner.height.saturating_sub(content_total_height) / 2;

    let mut constraints = vec![
        Constraint::Length(top_pad),
        Constraint::Length(2),          // [1] Status headline + uptime
        Constraint::Length(1),          // [2] Spacer
        Constraint::Length(btn_height), // [3] BIG CENTER BUTTON
        Constraint::Length(1),          // [4] Spacer
        Constraint::Length(3),          // [5] Selected Server Card
    ];
    if show_quick_chips {
        constraints.push(Constraint::Length(1)); // [6] Spacer
        constraints.push(Constraint::Length(3)); // [7] Quick Action Chips
    }
    constraints.push(Constraint::Min(0));

    let v = Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(inner);

    // --- 1. Status Headline & Uptime above the button ---
    draw_home_status_header(frame, app, v[1]);

    // --- 2. BIG CENTER POWER BUTTON (hover -> outline appears, mouse click -> toggles VPN) ---
    let btn_area = horiz_center(v[3], btn_width);
    draw_big_center_button(frame, app, btn_area);
    app.hitboxes.connect_button = Some(btn_area);

    // --- 3. Selected / Active Server Selector Card ---
    draw_server_selector_bar(frame, app, v[5]);

    // --- 4. Quick Action Chips ---
    if show_quick_chips {
        draw_quick_chips_row(frame, app, v[7]);
    }
}

fn draw_home_status_header(frame: &mut Frame, app: &App, area: Rect) {
    let engine_info = if let Some(ref active_eng) = app.daemon_status.engine {
        format!("{} ({active_eng})", app.settings.engine.as_str())
    } else {
        app.settings.engine.as_str().to_string()
    };

    let lines = if !app.daemon_reachable {
        vec![
            Line::from(Span::styled(
                "✖ Системный демон omavpnd не запущен",
                Style::default().fg(ACCENT_RED).add_modifier(Modifier::BOLD),
            )),
            Line::from(Span::styled(
                "Запустите: sudo systemctl start omavpnd",
                Style::default().fg(TEXT_MUTED),
            )),
        ]
    } else if app.daemon_status.running {
        let uptime = app
            .uptime_formatted()
            .unwrap_or_else(|| "00:00:00".to_string());
        let active_srv = app
            .daemon_status
            .active_profile_name
            .as_deref()
            .unwrap_or("VPN");
        vec![
            Line::from(vec![
                Span::styled(
                    "● СОЕДИНЕНИЕ ЗАЩИЩЕНО",
                    Style::default()
                        .fg(ACCENT_GREEN)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled("   •   ⏱ ", Style::default().fg(TEXT_MUTED)),
                Span::styled(
                    uptime,
                    Style::default()
                        .fg(TEXT_PRIMARY)
                        .add_modifier(Modifier::BOLD),
                ),
            ]),
            Line::from(vec![
                Span::styled("Активный узел: ", Style::default().fg(TEXT_MUTED)),
                Span::styled(
                    active_srv,
                    Style::default()
                        .fg(ACCENT_GREEN_BRIGHT)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!("  •  Ядро: {engine_info}"),
                    Style::default().fg(TEXT_MUTED),
                ),
            ]),
        ]
    } else {
        vec![
            Line::from(Span::styled(
                "○ VPN ОТКЛЮЧЁН",
                Style::default()
                    .fg(TEXT_PRIMARY)
                    .add_modifier(Modifier::BOLD),
            )),
            Line::from(Span::styled(
                format!(
                    "Режим: {}  •  Ядро: {}  •  Маршрут: {}",
                    app.settings.mode.as_str(),
                    engine_info,
                    app.settings.routing.as_str()
                ),
                Style::default().fg(TEXT_MUTED),
            )),
        ]
    };

    frame.render_widget(Paragraph::new(lines).alignment(Alignment::Center), area);
}

fn draw_big_center_button(frame: &mut Frame, app: &App, area: Rect) {
    let hovered = app.is_hovered(area);

    let (bg_normal, bg_hover, outline_color, ring_color, glyph, main_label, sub_label) =
        if let Some(ref busy) = app.busy_label {
            (
                Color::Rgb(58, 46, 20),
                Color::Rgb(74, 58, 26),
                ACCENT_AMBER,
                ACCENT_AMBER,
                "◌",
                "П О Д О Ж Д И Т Е . . .",
                busy.as_str(),
            )
        } else if app.daemon_status.running {
            (
                Color::Rgb(16, 56, 40),
                Color::Rgb(24, 78, 56),
                ACCENT_GREEN_BRIGHT,
                ACCENT_GREEN,
                "●",
                "О Т К Л Ю Ч И Т Ь",
                if hovered {
                    "Нажмите левой кнопкой мыши для отключения"
                } else {
                    "Туннель активен • Наведите и нажмите"
                },
            )
        } else if app.profiles.is_empty() {
            (
                Color::Rgb(28, 40, 62),
                Color::Rgb(40, 58, 90),
                ACCENT_CYAN,
                ACCENT_CYAN,
                "+",
                "Д О Б А В И Т Ь   V P N",
                "Нажмите, чтобы вставить ссылку подписки",
            )
        } else {
            (
                Color::Rgb(26, 40, 64),
                Color::Rgb(38, 58, 92),
                ACCENT_CYAN,
                ACCENT_CYAN,
                "○",
                "П О Д К Л Ю Ч И Т Ь",
                if hovered {
                    "Нажмите левой кнопкой мыши для запуска"
                } else {
                    "Наведите курсор и нажмите для защиты"
                },
            )
        };

    // Outline ("обводка") appears ONLY when hovered; Padding::uniform(1) keeps inner layout stationary!
    let block = if hovered {
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(
                Style::default()
                    .fg(outline_color)
                    .add_modifier(Modifier::BOLD),
            )
            .style(Style::default().bg(bg_hover))
    } else {
        Block::default()
            .borders(Borders::NONE)
            .padding(Padding::uniform(1))
            .style(Style::default().bg(bg_normal))
    };

    let ring_style = Style::default()
        .fg(if hovered { outline_color } else { ring_color })
        .add_modifier(Modifier::BOLD);
    let title_style = Style::default()
        .fg(Color::White)
        .add_modifier(Modifier::BOLD);
    let sub_style = Style::default().fg(if app.daemon_status.running {
        Color::Rgb(167, 243, 208)
    } else {
        TEXT_MUTED
    });

    let inner_h = area.height.saturating_sub(2);
    let lines = if inner_h >= 7 {
        vec![
            Line::from(""),
            Line::from(Span::styled("╭───────╮", ring_style)),
            Line::from(Span::styled(format!("│   {glyph}   │"), ring_style)),
            Line::from(Span::styled("╰───────╯", ring_style)),
            Line::from(""),
            Line::from(Span::styled(main_label, title_style)),
            Line::from(Span::styled(sub_label, sub_style)),
        ]
    } else if inner_h >= 5 {
        vec![
            Line::from(Span::styled("╭─────╮", ring_style)),
            Line::from(Span::styled(format!("│  {glyph}  │"), ring_style)),
            Line::from(Span::styled("╰─────╯", ring_style)),
            Line::from(Span::styled(main_label, title_style)),
            Line::from(Span::styled(sub_label, sub_style)),
        ]
    } else {
        vec![
            Line::from(""),
            Line::from(vec![
                Span::styled(format!("{glyph}  "), ring_style),
                Span::styled(main_label, title_style),
            ]),
            Line::from(Span::styled(sub_label, sub_style)),
        ]
    };

    let button = Paragraph::new(lines)
        .alignment(Alignment::Center)
        .block(block);
    frame.render_widget(button, area);
}

fn draw_server_selector_bar(frame: &mut Frame, app: &mut App, area: Rect) {
    let total_w = 60u16.min(area.width.saturating_sub(2));
    let bar = horiz_center(area, total_w);

    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length(5), // Prev [ ◀ ]
            Constraint::Length(1),
            Constraint::Min(20),   // Server Card
            Constraint::Length(1),
            Constraint::Length(5), // Next [ ▶ ]
        ])
        .split(bar);

    render_hover_chip(frame, app, cols[0], "◀", ACCENT_CYAN);
    app.hitboxes.prev_server_btn = Some(cols[0]);

    let card_hovered = app.is_hovered(cols[2]);
    let card_block = if card_hovered {
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(ACCENT_CYAN).add_modifier(Modifier::BOLD))
            .style(Style::default().bg(SURFACE_CARD_HOVER))
    } else {
        Block::default()
            .borders(Borders::NONE)
            .padding(Padding::uniform(1))
            .style(Style::default().bg(SURFACE_CARD))
    };

    let line = if let Some(p) = app.current_selected_profile() {
        let (ping_txt, ping_col) = match p.latency_ms {
            Some(ms) if ms >= 0 && ms < 150 => (format!("{ms} ms"), ACCENT_GREEN),
            Some(ms) if ms >= 0 && ms < 350 => (format!("{ms} ms"), ACCENT_AMBER),
            Some(ms) if ms >= 0 => (format!("{ms} ms"), ACCENT_RED),
            Some(_) => ("timeout".to_string(), ACCENT_RED),
            None => ("— ms".to_string(), TEXT_MUTED),
        };
        Line::from(vec![
            Span::styled(
                p.display_name().to_string(),
                Style::default()
                    .fg(TEXT_PRIMARY)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("  •  {}  •  ", p.protocol.as_str()),
                Style::default().fg(TEXT_MUTED),
            ),
            Span::styled(
                ping_txt,
                Style::default().fg(ping_col).add_modifier(Modifier::BOLD),
            ),
        ])
    } else {
        Line::from(Span::styled(
            "Список серверов пуст • Нажмите, чтобы добавить",
            Style::default().fg(TEXT_MUTED),
        ))
    };

    frame.render_widget(
        Paragraph::new(line)
            .alignment(Alignment::Center)
            .block(card_block),
        cols[2],
    );
    app.hitboxes.server_card = Some(cols[2]);

    render_hover_chip(frame, app, cols[4], "▶", ACCENT_CYAN);
    app.hitboxes.next_server_btn = Some(cols[4]);
}

fn draw_quick_chips_row(frame: &mut Frame, app: &mut App, area: Rect) {
    let mode_short = match app.settings.mode {
        omavpn_core::models::RunMode::Tun => "⇄ TUN",
        omavpn_core::models::RunMode::ProxyOnly => "⇄ Proxy",
    };
    let core_label = format!("◈ {}", app.settings.engine.as_str());

    let chips: [(QuickAction, String, u16); 4] = [
        (QuickAction::Ping, "✦ Пинг".to_string(), 12),
        (QuickAction::AddLink, "+ Ссылка".to_string(), 14),
        (QuickAction::ToggleMode, mode_short.to_string(), 13),
        (QuickAction::CycleEngine, core_label, 16),
    ];

    let total_w: u16 = chips.iter().map(|(_, _, w)| *w).sum::<u16>() + (chips.len() as u16 - 1);
    if area.width < total_w {
        return;
    }

    let row_area = horiz_center(area, total_w);
    let mut x = row_area.x;
    for (qa, text, w) in chips {
        let rect = Rect::new(x, row_area.y, w, 3);
        render_hover_chip(frame, app, rect, &text, ACCENT_CYAN);
        app.hitboxes.quick_actions.push((qa, rect));
        x += w + 1;
    }
}

fn render_hover_chip(frame: &mut Frame, app: &App, area: Rect, label: &str, accent: Color) {
    let hovered = app.is_hovered(area);
    let block = if hovered {
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(accent).add_modifier(Modifier::BOLD))
            .style(Style::default().bg(SURFACE_CARD_HOVER))
    } else {
        Block::default()
            .borders(Borders::NONE)
            .padding(Padding::uniform(1))
            .style(Style::default().bg(SURFACE_CARD))
    };

    let text_style = if hovered {
        Style::default()
            .fg(Color::White)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(TEXT_PRIMARY)
    };

    frame.render_widget(
        Paragraph::new(Span::styled(label, text_style))
            .alignment(Alignment::Center)
            .block(block),
        area,
    );
}

fn draw_servers(frame: &mut Frame, app: &mut App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Top toolbar chips
            Constraint::Min(5),    // Server table
        ])
        .split(area);

    // Top action bar
    let actions = [
        (QuickAction::Ping, "✦ Пинг всех", 16u16),
        (QuickAction::AddLink, "+ Добавить ссылку", 22u16),
    ];
    let mut x = chunks[0].x;
    for (qa, label, w) in actions {
        if x + w <= chunks[0].x + chunks[0].width {
            let r = Rect::new(x, chunks[0].y, w, 3);
            render_hover_chip(frame, app, r, label, ACCENT_CYAN);
            app.hitboxes.quick_actions.push((qa, r));
            x += w + 1;
        }
    }

    let table_area = chunks[1];
    let title = if app.search_query.is_empty() {
        format!(" Серверы ({}) ", app.profiles.len())
    } else {
        format!(
            " Серверы ({}) [фильтр: {}] ",
            app.filtered_profiles().len(),
            app.search_query
        )
    };

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(BORDER_SUBTLE))
        .title(Span::styled(
            title,
            Style::default()
                .fg(ACCENT_CYAN)
                .add_modifier(Modifier::BOLD),
        ));
    let inner = block.inner(table_area);

    let mut table_state = TableState::default()
        .with_offset(app.server_scroll_offset)
        .with_selected(if app.filtered_profiles().is_empty() {
            None
        } else {
            Some(app.selected_server)
        });

    let active_id = app
        .daemon_status
        .active_profile_id
        .as_deref()
        .map(str::to_string);
    let is_running = app.daemon_status.running;
    let selected_idx = app.selected_server;

    let profile_snapshots: Vec<(String, String, String, String, Option<i64>)> = app
        .filtered_profiles()
        .into_iter()
        .map(|(_, p)| {
            (
                p.id.clone(),
                p.display_name().to_string(),
                p.protocol.as_str().to_string(),
                format!("{}:{}", p.server, p.port),
                p.latency_ms,
            )
        })
        .collect();

    // Compute visible row rects for mouse hover & click
    // Header uses 2 rows (1 text + 1 bottom_margin)
    let rows_start_y = inner.y.saturating_add(2);
    let visible_capacity = inner.height.saturating_sub(2) as usize;

    // Adjust scroll offset so selected_server is always visible
    if selected_idx < app.server_scroll_offset {
        app.server_scroll_offset = selected_idx;
    } else if visible_capacity > 0 && selected_idx >= app.server_scroll_offset + visible_capacity {
        app.server_scroll_offset = selected_idx + 1 - visible_capacity;
    }
    *table_state.offset_mut() = app.server_scroll_offset;

    let mut hovered_row: Option<usize> = None;
    for vis_i in 0..visible_capacity {
        let data_idx = app.server_scroll_offset + vis_i;
        if data_idx >= profile_snapshots.len() {
            break;
        }
        let r = Rect::new(inner.x, rows_start_y + vis_i as u16, inner.width, 1);
        if app.is_hovered(r) {
            hovered_row = Some(data_idx);
        }
        app.hitboxes.server_rows.push((data_idx, r));
    }

    let rows: Vec<Row> = profile_snapshots
        .iter()
        .enumerate()
        .map(|(row_idx, (id, name, proto, endpoint, latency))| {
            let is_active = is_running && active_id.as_deref() == Some(id.as_str());
            let marker = if is_active { " ●" } else { "  " };
            let latency_cell = match latency {
                Some(ms) if *ms >= 0 => {
                    let color = if *ms < 150 {
                        ACCENT_GREEN
                    } else if *ms < 350 {
                        ACCENT_AMBER
                    } else {
                        ACCENT_RED
                    };
                    Cell::from(format!("{ms} ms")).style(
                        Style::default().fg(color).add_modifier(Modifier::BOLD),
                    )
                }
                Some(_) => Cell::from("timeout").style(Style::default().fg(ACCENT_RED)),
                None => Cell::from("—").style(Style::default().fg(TEXT_MUTED)),
            };

            let style = if row_idx == selected_idx {
                Style::default()
                    .bg(Color::Rgb(38, 56, 88))
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD)
            } else if hovered_row == Some(row_idx) {
                Style::default()
                    .bg(SURFACE_CARD_HOVER)
                    .fg(TEXT_PRIMARY)
            } else if is_active {
                Style::default().fg(ACCENT_GREEN_BRIGHT)
            } else {
                Style::default().fg(TEXT_PRIMARY)
            };

            Row::new(vec![
                Cell::from(format!("{:>2}.", row_idx + 1)).style(Style::default().fg(TEXT_MUTED)),
                Cell::from(marker).style(Style::default().fg(ACCENT_GREEN)),
                Cell::from(name.clone()),
                Cell::from(proto.clone()).style(Style::default().fg(ACCENT_CYAN)),
                Cell::from(endpoint.clone()).style(Style::default().fg(TEXT_MUTED)),
                latency_cell,
            ])
            .style(style)
        })
        .collect();

    let header = Row::new(vec![" #", "", "Сервер", "Протокол", "Адрес", "Пинг"])
        .style(
            Style::default()
                .fg(ACCENT_CYAN)
                .add_modifier(Modifier::BOLD),
        )
        .bottom_margin(1);

    let widths = [
        Constraint::Length(4),
        Constraint::Length(3),
        Constraint::Percentage(40),
        Constraint::Length(10),
        Constraint::Percentage(33),
        Constraint::Length(10),
    ];

    let table = Table::new(rows, widths).header(header).block(block);
    frame.render_stateful_widget(table, table_area, &mut table_state);
}

fn draw_subscriptions(frame: &mut Frame, app: &mut App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(5)])
        .split(area);

    let actions = [
        (QuickAction::AddSubscription, "+ Новая подписка", 21u16),
        (QuickAction::UpdateSubscriptions, "↻ Обновить все", 18u16),
        (QuickAction::DeleteSubscription, "✕ Удалить", 13u16),
    ];
    let mut x = chunks[0].x;
    for (qa, label, w) in actions {
        if x + w <= chunks[0].x + chunks[0].width {
            let accent = if qa == QuickAction::DeleteSubscription {
                ACCENT_RED
            } else {
                ACCENT_CYAN
            };
            let r = Rect::new(x, chunks[0].y, w, 3);
            render_hover_chip(frame, app, r, label, accent);
            app.hitboxes.quick_actions.push((qa, r));
            x += w + 1;
        }
    }

    let list_area = chunks[1];
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(BORDER_SUBTLE))
        .title(Span::styled(
            format!(" Подписки ({}) ", app.subscriptions.len()),
            Style::default()
                .fg(ACCENT_CYAN)
                .add_modifier(Modifier::BOLD),
        ));
    let inner = block.inner(list_area);

    let items: Vec<ListItem> = if app.subscriptions.is_empty() {
        vec![ListItem::new(Span::styled(
            " Подписок пока нет. Нажмите «＋ Новая подписка» или клавишу 'a'.",
            Style::default().fg(TEXT_MUTED),
        ))]
    } else {
        let mut out = Vec::with_capacity(app.subscriptions.len());
        for (i, sub) in app.subscriptions.iter().enumerate() {
            let row_rect = Rect::new(inner.x, inner.y + i as u16, inner.width, 1);
            let hovered = i < inner.height as usize && app.is_hovered(row_rect);
            if i < inner.height as usize {
                app.hitboxes.sub_rows.push((i, row_rect));
            }
            let updated = sub
                .last_updated
                .map(|dt| dt.format("%Y-%m-%d %H:%M").to_string())
                .unwrap_or_else(|| "никогда".to_string());
            let style = if i == app.selected_sub {
                Style::default()
                    .bg(Color::Rgb(38, 56, 88))
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD)
            } else if hovered {
                Style::default().bg(SURFACE_CARD_HOVER).fg(TEXT_PRIMARY)
            } else {
                Style::default().fg(TEXT_PRIMARY)
            };
            out.push(
                ListItem::new(format!(
                    " {}  •  {}  (обновлено: {})",
                    sub.name, sub.url, updated
                ))
                .style(style),
            );
        }
        out
    };

    frame.render_widget(List::new(items).block(block), list_area);
}

fn draw_logs(frame: &mut Frame, app: &mut App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(5)])
        .split(area);

    let actions = [
        (QuickAction::RefreshLogs, "↻ Обновить логи", 19u16),
        (QuickAction::BottomLogs, "↓ В конец", 13u16),
    ];
    let mut x = chunks[0].x;
    for (qa, label, w) in actions {
        if x + w <= chunks[0].x + chunks[0].width {
            let r = Rect::new(x, chunks[0].y, w, 3);
            render_hover_chip(frame, app, r, label, ACCENT_CYAN);
            app.hitboxes.quick_actions.push((qa, r));
            x += w + 1;
        }
    }

    let lines: Vec<Line> = if app.logs.is_empty() {
        vec![Line::from(Span::styled(
            " Логов пока нет. Подключитесь к серверу или нажмите «↻ Обновить логи».",
            Style::default().fg(TEXT_MUTED),
        ))]
    } else {
        let max_start = app.logs.len().saturating_sub(1);
        let start = app.log_scroll.min(max_start);
        app.logs[start..]
            .iter()
            .map(|l| {
                let col = if l.contains("ERROR") || l.contains("[Error]") {
                    ACCENT_RED
                } else if l.contains("WARN") || l.contains("[Warning]") {
                    ACCENT_AMBER
                } else if l.starts_with("[xray]") {
                    Color::Rgb(192, 132, 252)
                } else if l.starts_with("[omavpnd]") {
                    ACCENT_GREEN
                } else {
                    TEXT_PRIMARY
                };
                Line::from(Span::styled(l.as_str(), Style::default().fg(col)))
            })
            .collect()
    };

    let paragraph = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(BORDER_SUBTLE))
                .title(Span::styled(
                    " Журнал ядер (sing-box / xray-core) ",
                    Style::default()
                        .fg(ACCENT_CYAN)
                        .add_modifier(Modifier::BOLD),
                )),
        );
    frame.render_widget(paragraph, chunks[1]);
}

fn draw_settings(frame: &mut Frame, app: &mut App, area: Rect) {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(BORDER_SUBTLE))
        .title(Span::styled(
            " Настройки (клик мышью или Enter для переключения) ",
            Style::default()
                .fg(ACCENT_CYAN)
                .add_modifier(Modifier::BOLD),
        ));
    let inner = block.inner(area);

    let interactive_rows = [
        (
            "Режим работы",
            app.settings.mode.as_str().to_string(),
            true,
        ),
        (
            "Прокси-ядро",
            format!("{} (Auto / sing-box / xray)", app.settings.engine.as_str()),
            true,
        ),
        (
            "Маршрутизация",
            app.settings.routing.as_str().to_string(),
            true,
        ),
        (
            "Поддержка IPv6",
            if app.settings.ipv6_enabled {
                "Включена".to_string()
            } else {
                "Выключена".to_string()
            },
            true,
        ),
        (
            "TUN интерфейс",
            format!("{} (MTU {})", app.settings.tun_interface, app.settings.tun_mtu),
            false,
        ),
        (
            "Локальный прокси",
            format!("127.0.0.1:{}", app.settings.mixed_port),
            false,
        ),
        ("Удалённый DNS", app.settings.remote_dns.clone(), false),
        (
            "Папка конфигов",
            app.storage.base_dir().display().to_string(),
            false,
        ),
    ];

    let mut items = Vec::with_capacity(interactive_rows.len());
    for (i, (label, val, clickable)) in interactive_rows.iter().enumerate() {
        let row_rect = Rect::new(inner.x, inner.y + i as u16, inner.width, 1);
        let hovered = *clickable && i < inner.height as usize && app.is_hovered(row_rect);
        if *clickable && i < inner.height as usize {
            app.hitboxes.setting_rows.push((i, row_rect));
        }

        let style = if *clickable && i == app.selected_setting {
            Style::default()
                .bg(Color::Rgb(38, 56, 88))
                .fg(Color::White)
                .add_modifier(Modifier::BOLD)
        } else if hovered {
            Style::default().bg(SURFACE_CARD_HOVER).fg(TEXT_PRIMARY)
        } else if *clickable {
            Style::default().fg(TEXT_PRIMARY)
        } else {
            Style::default().fg(TEXT_MUTED)
        };

        let badge = if *clickable { " ⇄ " } else { "   " };
        items.push(
            ListItem::new(Line::from(vec![
                Span::styled(badge, Style::default().fg(ACCENT_CYAN)),
                Span::raw(format!("{label:<20} : ")),
                Span::styled(
                    val.clone(),
                    if *clickable {
                        Style::default()
                            .fg(ACCENT_GREEN_BRIGHT)
                            .add_modifier(Modifier::BOLD)
                    } else {
                        Style::default().fg(TEXT_MUTED)
                    },
                ),
            ]))
            .style(style),
        );
    }

    frame.render_widget(List::new(items).block(block), area);
}

fn draw_footer(frame: &mut Frame, app: &App, area: Rect) {
    let hints = match app.tab {
        Tab::Home => {
            "Мышь: наведите и нажмите на кнопку | Стрелки: сменить сервер | p: пинг | a: вставить ссылку | 1-5/Tab: вкладки | q: выход"
        }
        Tab::Servers => {
            "Клик: выбрать (повторный — подключить) | Колесо/j/k: скролл | p: пинг | s: сорт. | /: фильтр | d: удалить | q: выход"
        }
        Tab::Subscriptions => "a: добавить | u/Enter: обновить | d: удалить | Tab: вкладки | q: выход",
        Tab::Logs => "Колесо/j/k: прокрутка | g/G: начало/конец | u: обновить | q: выход",
        Tab::Settings => "Клик мышью или Enter: переключить параметр | j/k: выбор | q: выход",
    };

    let text = vec![
        Line::from(Span::styled(
            format!(" {}", app.status_message),
            Style::default().fg(ACCENT_AMBER),
        )),
        Line::from(Span::styled(
            format!(" {hints}"),
            Style::default().fg(TEXT_MUTED),
        )),
    ];
    frame.render_widget(Paragraph::new(text), area);
}

fn draw_input_popup(frame: &mut Frame, app: &App) {
    let (title, height) = match &app.input_mode {
        InputMode::Search => (
            " Фильтр серверов (Enter: применить, Esc: отмена) ".to_string(),
            5,
        ),
        InputMode::AddLink => (
            " Вставьте VPN-ссылку или подписку (Ctrl+V / Shift+Insert, Enter: ок, Esc: отмена) "
                .to_string(),
            7,
        ),
        InputMode::AddSubName => (
            " Новая подписка — Имя (Enter: далее, Esc: отмена) ".to_string(),
            5,
        ),
        InputMode::AddSubUrl { name } => (
            format!(" Подписка '{name}' — URL (Ctrl+V: вставить, Enter: сохранить) "),
            7,
        ),
        InputMode::Normal => return,
    };

    let popup = centered_rect(78, height, frame.area());
    frame.render_widget(Clear, popup);
    let input = Paragraph::new(app.input_buffer.as_str())
        .wrap(Wrap { trim: false })
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(ACCENT_CYAN).add_modifier(Modifier::BOLD))
                .style(Style::default().bg(SURFACE_CARD))
                .title(title),
        );
    frame.render_widget(input, popup);
}

fn horiz_center(area: Rect, width: u16) -> Rect {
    let w = width.min(area.width);
    let x = area.x + (area.width.saturating_sub(w)) / 2;
    Rect::new(x, area.y, w, area.height)
}

fn centered_rect(percent_x: u16, height: u16, r: Rect) -> Rect {
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(1),
            Constraint::Length(height),
            Constraint::Min(1),
        ])
        .split(r);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(vertical[1])[1]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::DaemonClient;
    use crate::tui::app::{PendingAction, UiHitboxes};
    use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
    use omavpn_core::models::{AppSettings, DaemonStatus};
    use omavpn_core::parser::parse_uri;
    use omavpn_core::storage::Storage;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    fn dummy_app() -> App {
        let dir = std::env::temp_dir().join("omavpn-ui-test");
        let storage = Storage::open_at(dir).unwrap();
        let client = DaemonClient::new("/tmp/nonexistent-omavpn.sock");
        let profile = parse_uri(
            "vless://11111111-2222-3333-4444-555555555555@example.com:443?security=none#NL",
        )
        .unwrap();
        App {
            storage,
            client,
            tab: Tab::Home,
            input_mode: InputMode::Normal,
            input_buffer: String::new(),
            search_query: String::new(),
            profiles: vec![profile],
            subscriptions: Vec::new(),
            settings: AppSettings::default(),
            daemon_status: DaemonStatus::default(),
            daemon_reachable: true,
            logs: Vec::new(),
            selected_server: 0,
            server_scroll_offset: 0,
            selected_sub: 0,
            selected_setting: 0,
            log_scroll: 0,
            mouse_pos: None,
            hitboxes: UiHitboxes::default(),
            pending_action: None,
            busy_label: None,
            status_message: "Ready".to_string(),
            should_quit: false,
        }
    }

    #[tokio::test]
    async fn center_button_shows_outline_on_hover_and_clicks() {
        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut app = dummy_app();

        // 1. Render without hover -> button has NO border outline at top-left corner
        terminal.draw(|f| draw(f, &mut app)).unwrap();
        let btn = app.hitboxes.connect_button.expect("button hitbox recorded");
        assert!(btn.width >= 40 && btn.height >= 7);
        // Verify centered horizontally in 100-col frame
        assert!((btn.x as i32 - (100 - btn.width as i32) / 2).abs() <= 1);

        let top_left_unhovered = terminal.backend().buffer()[(btn.x, btn.y)].symbol().to_string();
        assert_eq!(top_left_unhovered, " ", "no outline when not hovered");

        // 2. Move mouse onto the center of the button -> outline ('╭') appears!
        let cx = btn.x + btn.width / 2;
        let cy = btn.y + btn.height / 2;
        app.handle_mouse(MouseEvent {
            kind: MouseEventKind::Moved,
            column: cx,
            row: cy,
            modifiers: KeyModifiers::NONE,
        })
        .await;

        terminal.draw(|f| draw(f, &mut app)).unwrap();
        let top_left_hovered = terminal.backend().buffer()[(btn.x, btn.y)].symbol().to_string();
        let bottom_right_hovered = terminal.backend().buffer()
            [(btn.x + btn.width - 1, btn.y + btn.height - 1)]
            .symbol()
            .to_string();
        assert_eq!(top_left_hovered, "╭", "rounded outline appears on hover");
        assert_eq!(bottom_right_hovered, "╯", "rounded outline bottom-right corner");

        // 3. Click left mouse button inside center button -> triggers ToggleConnection!
        app.handle_mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: cx,
            row: cy,
            modifiers: KeyModifiers::NONE,
        })
        .await;
        assert!(matches!(
            app.pending_action,
            Some(PendingAction::ToggleConnection)
        ));
    }
}
