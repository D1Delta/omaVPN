pub mod app;
pub mod theme;
pub mod ui;

use std::io;
use std::panic;
use std::time::{Duration, Instant};

use anyhow::Result;
use crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    Event, MouseEventKind,
};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use omavpn_core::storage::Storage;
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;

use crate::client::DaemonClient;
use crate::tui::app::App;

fn restore_terminal() {
    let _ = disable_raw_mode();
    let mut stdout = io::stdout();
    let _ = execute!(
        stdout,
        DisableMouseCapture,
        DisableBracketedPaste,
        LeaveAlternateScreen
    );
}

pub async fn run(storage: Storage, client: DaemonClient) -> Result<()> {
    let mut app = App::new(storage, client).await?;

    let default_hook = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        restore_terminal();
        default_hook(info);
    }));

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(
        stdout,
        EnterAlternateScreen,
        EnableBracketedPaste,
        EnableMouseCapture
    )?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let res = event_loop(&mut terminal, &mut app).await;

    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        DisableMouseCapture,
        DisableBracketedPaste,
        LeaveAlternateScreen
    )?;
    terminal.show_cursor()?;

    res
}

async fn event_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
) -> Result<()> {
    let daemon_poll_rate = Duration::from_secs(2);
    let ui_tick_rate = Duration::from_secs(1);
    let mut last_daemon_poll = Instant::now();
    let mut last_ui_tick = Instant::now();

    let sig_reload = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    #[cfg(unix)]
    {
        let flag = std::sync::Arc::clone(&sig_reload);
        tokio::spawn(async move {
            if let Ok(mut sig) =
                tokio::signal::unix::signal(tokio::signal::unix::SignalKind::user_defined2())
            {
                while sig.recv().await.is_some() {
                    flag.store(true, std::sync::atomic::Ordering::Relaxed);
                }
            }
        });
    }

    loop {
        if sig_reload.swap(false, std::sync::atomic::Ordering::Relaxed) {
            app.force_reload_theme();
        }

        terminal.draw(|f| ui::draw(f, app))?;

        if let Some(action) = app.pending_action.take() {
            app.execute_pending(action).await;
            app.busy_label = None;
            last_daemon_poll = Instant::now();
            last_ui_tick = Instant::now();
            continue;
        }

        if app.should_quit {
            break;
        }

        let wait_daemon = daemon_poll_rate.saturating_sub(last_daemon_poll.elapsed());
        let wait_ui = ui_tick_rate.saturating_sub(last_ui_tick.elapsed());
        let timeout = wait_daemon.min(wait_ui).min(Duration::from_millis(250));

        if event::poll(timeout)? {
            process_one_event(event::read()?, app).await;

            // Coalesce queued mouse-move events so hover outlines track the cursor with zero lag
            while !app.should_quit
                && app.pending_action.is_none()
                && event::poll(Duration::ZERO)?
            {
                let next_ev = event::read()?;
                let is_move = matches!(
                    next_ev,
                    Event::Mouse(m) if matches!(m.kind, MouseEventKind::Moved | MouseEventKind::Drag(_))
                );
                process_one_event(next_ev, app).await;
                if !is_move {
                    break;
                }
            }
        }

        if last_ui_tick.elapsed() >= ui_tick_rate {
            app.reload_theme_if_changed();
            last_ui_tick = Instant::now();
        }

        if last_daemon_poll.elapsed() >= daemon_poll_rate {
            app.refresh_daemon().await;
            last_daemon_poll = Instant::now();
        }
    }

    Ok(())
}

async fn process_one_event(ev: Event, app: &mut App) {
    match ev {
        Event::Key(key) => app.handle_key(key).await,
        Event::Mouse(mouse) => app.handle_mouse(mouse).await,
        Event::Paste(text) => app.handle_paste(text),
        _ => {}
    }
}
