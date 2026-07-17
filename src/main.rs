mod app;
mod config;
mod extract;
mod form;
mod lister;
mod partition;
mod progress;

use app::{AppState, Phase, Screen, SharedState};
use clap::Parser;
use crossterm::event::{self, Event, KeyCode};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use std::io::stdout;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::RwLock;

#[derive(Parser)]
#[command(name = "extractdata", about = "Extract Hive-partitioned Parquet data from S3 by date range")]
struct Cli {
    #[arg(short, long, default_value = "./config.toml")]
    config: PathBuf,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();

    let cli = Cli::parse();

    let cfg = config::Config::from_file(&cli.config).ok();
    let state: SharedState = Arc::new(RwLock::new(AppState::new(cli.config, cfg.as_ref())));

    enable_raw_mode()?;
    let mut stdout = stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    terminal.clear()?;

    let tick_rate = Duration::from_millis(100);

    loop {
        {
            let s = state.read().await;
            terminal.draw(|f| match s.screen {
                Screen::Form => form::render_form(f, &s),
                Screen::Progress => progress::render_progress(f, &s),
            })?;
        }

        if !event::poll(tick_rate)? {
            continue;
        }

        match event::read()? {
            Event::Key(key) => {
                let should_quit = {
                    let s = state.read().await;
                    match s.screen {
                        Screen::Form => {
                            drop(s);
                            form::handle_form_key(Arc::clone(&state), key).await
                        }
                        Screen::Progress => {
                            drop(s);
                            handle_progress_key(Arc::clone(&state), key).await
                        }
                    }
                };
                if should_quit {
                    break;
                }
            }
            Event::Resize(_, _) => {
                terminal.clear()?;
            }
            _ => {}
        }
    }

    // Clean up
    {
        let mut s = state.write().await;
        s.cancel.store(true, Ordering::Relaxed);
        if let Some(handle) = s.extract_handle.take() {
            handle.abort();
        }
    }

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    Ok(())
}

async fn handle_progress_key(state: SharedState, key: event::KeyEvent) -> bool {
    match key.code {
        KeyCode::Char('c') | KeyCode::Char('C') => {
            let mut s = state.write().await;
            if matches!(s.progress.phase, Phase::Extracting | Phase::Listing) {
                s.cancel.store(true, Ordering::Relaxed);
                if let Some(handle) = s.extract_handle.take() {
                    handle.abort();
                }
                s.progress.phase = Phase::Cancelled;
            }
            false
        }
        KeyCode::Char('b') | KeyCode::Char('B') => {
            let mut s = state.write().await;
            if matches!(
                s.progress.phase,
                Phase::Done | Phase::Cancelled | Phase::Error(_)
            ) {
                s.screen = Screen::Form;
                s.progress = app::ProgressState::new();
            }
            false
        }
        KeyCode::Up => {
            let mut s = state.write().await;
            if s.progress.log_scroll > 0 {
                s.progress.log_scroll -= 1;
            }
            false
        }
        KeyCode::Down => {
            let mut s = state.write().await;
            let max = s.progress.log.len().saturating_sub(1);
            if s.progress.log_scroll < max {
                s.progress.log_scroll += 1;
            }
            false
        }
        KeyCode::PageUp => {
            let mut s = state.write().await;
            s.progress.log_scroll = s.progress.log_scroll.saturating_sub(6);
            false
        }
        KeyCode::PageDown => {
            let mut s = state.write().await;
            s.progress.log_scroll = (s.progress.log_scroll + 6)
                .min(s.progress.log.len().saturating_sub(1));
            false
        }
        KeyCode::Char('q') | KeyCode::Char('Q') | KeyCode::Esc => true,
        _ => false,
    }
}
