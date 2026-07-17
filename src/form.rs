use crate::app::{AppState, OutputMode, Phase, SharedState};
use crate::config::Config;
use crate::extract;
use crate::lister::S3Lister;
use chrono::NaiveDate;

use crossterm::event::KeyEvent;
use object_store::ObjectStore;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, Borders, List, ListItem, Paragraph},
    Frame,
};

pub fn render_form(frame: &mut Frame, state: &AppState) {
    let area = frame.area();

    let main_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(1),
            Constraint::Length(3),
        ])
        .split(area);

    // Header
    let header = Block::default()
        .borders(Borders::ALL)
        .title(" extractdata ")
        .title_alignment(Alignment::Center)
        .border_style(Style::default().fg(Color::Cyan));
    frame.render_widget(header, main_layout[0]);

    // Body
    let body = Block::default().borders(Borders::NONE);
    let body_area = body.inner(main_layout[1]);
    frame.render_widget(body, main_layout[1]);
    render_form_body(frame, body_area, state);

    // Footer (message + help)
    render_footer(frame, main_layout[2], state);
}

fn render_footer(frame: &mut Frame, area: Rect, state: &AppState) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Length(2)])
        .split(area);

    // Message
    let msg_style = if state.message.is_empty() {
        Style::default()
    } else if state.message.starts_with("✓") {
        Style::default().fg(Color::Green)
    } else if state.message.starts_with("✗") || state.message.starts_with("Error") {
        Style::default().fg(Color::Red)
    } else {
        Style::default().fg(Color::Yellow)
    };
    frame.render_widget(
        Paragraph::new(Text::from(state.message.as_str())).style(msg_style),
        chunks[0],
    );

    // Help
    let help = Line::from(vec![
        Span::raw("Tab/Enter: next  |  Shift+Tab: prev  |  Esc: quit  |  "),
        Span::styled("Start", Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)),
        Span::raw(" on button to extract"),
    ]);
    frame.render_widget(Paragraph::new(help).style(Style::default().fg(Color::DarkGray)), chunks[1]);
}

fn render_form_body(frame: &mut Frame, area: Rect, state: &AppState) {
    let sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(7),  // S3 config
            Constraint::Length(7),  // Date range start
            Constraint::Length(7),  // Date range end
            Constraint::Length(7),  // Output config
            Constraint::Length(3),  // Buttons
        ])
        .split(area);

    render_s3_section(frame, sections[0], state);
    render_date_section_start(frame, sections[1], state);
    render_date_section_end(frame, sections[2], state);
    render_output_section(frame, sections[3], state);
    render_button_section(frame, sections[4], state);
}

fn field_style(state: &AppState, idx: usize) -> Style {
    if state.focus == idx {
        Style::default().fg(Color::Black).bg(Color::White)
    } else {
        Style::default().fg(Color::White).bg(Color::Black)
    }
}

fn label_style(state: &AppState, idx: usize) -> Style {
    if state.focus == idx {
        Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::DarkGray)
    }
}

fn render_s3_section(frame: &mut Frame, area: Rect, state: &AppState) {
    let block = Block::default()
        .title(" S3 Configuration ")
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Blue));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(2),
        ])
        .split(inner);

    render_field(frame, rows[0], "Bucket", 0, state);
    render_field(frame, rows[1], "Prefix", 1, state);
    render_field(frame, rows[2], "Region", 2, state);
    render_field(frame, rows[3], "Source", 3, state);

    // Discovered sources list
    if !state.sources.is_empty() {
        let source_items: Vec<ListItem> = state
            .sources
            .iter()
            .map(|s| ListItem::new(Line::from(Span::raw(format!("  {}", s)))))
            .collect();
        let source_list = List::new(source_items)
            .style(Style::default().fg(Color::Green))
            .highlight_style(Style::default().add_modifier(Modifier::BOLD));
        frame.render_widget(source_list, rows[4]);
    }
}

fn render_date_section_start(frame: &mut Frame, area: Rect, state: &AppState) {
    let block = Block::default()
        .title(" Start Date/Time ")
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Blue));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Length(1), Constraint::Length(1)])
        .split(inner);

    // Labels
    let labels = Line::from(vec![
        Span::styled("  Year  ", label_style(state, 4)),
        Span::styled("  Month ", label_style(state, 5)),
        Span::styled("  Day   ", label_style(state, 6)),
        Span::styled("  Hour  ", label_style(state, 7)),
        Span::styled("  Min   ", label_style(state, 8)),
    ]);
    frame.render_widget(Paragraph::new(labels), rows[0]);

    // Values
    let val_4 = state.field_value(4);
    let val_5 = state.field_value(5);
    let val_6 = state.field_value(6);
    let val_7 = state.field_value(7);
    let val_8 = state.field_value(8);
    let values = Line::from(vec![
        Span::styled(format!(" [{}]", pad_field(val_4, 4)), field_style(state, 4)),
        Span::styled(format!(" [{}]", pad_field(val_5, 2)), field_style(state, 5)),
        Span::styled(format!(" [{}]", pad_field(val_6, 2)), field_style(state, 6)),
        Span::styled(format!(" [{}]", pad_field(val_7, 2)), field_style(state, 7)),
        Span::styled(format!(" [{}]", pad_field(val_8, 2)), field_style(state, 8)),
    ]);
    frame.render_widget(Paragraph::new(values), rows[1]);

    // Placeholder hint
    let hint = Line::from(vec![Span::raw("   YYYY    MM     DD     HH     MM")]);
    frame.render_widget(
        Paragraph::new(hint).style(Style::default().fg(Color::DarkGray)),
        rows[2],
    );
}

fn render_date_section_end(frame: &mut Frame, area: Rect, state: &AppState) {
    let block = Block::default()
        .title(" End Date/Time ")
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Blue));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Length(1), Constraint::Length(1)])
        .split(inner);

    let labels = Line::from(vec![
        Span::styled("  Year  ", label_style(state, 9)),
        Span::styled("  Month ", label_style(state, 10)),
        Span::styled("  Day   ", label_style(state, 11)),
        Span::styled("  Hour  ", label_style(state, 12)),
        Span::styled("  Min   ", label_style(state, 13)),
    ]);
    frame.render_widget(Paragraph::new(labels), rows[0]);

    let val_9 = state.field_value(9);
    let val_10 = state.field_value(10);
    let val_11 = state.field_value(11);
    let val_12 = state.field_value(12);
    let val_13 = state.field_value(13);
    let values = Line::from(vec![
        Span::styled(format!(" [{}]", pad_field(val_9, 4)), field_style(state, 9)),
        Span::styled(format!(" [{}]", pad_field(val_10, 2)), field_style(state, 10)),
        Span::styled(format!(" [{}]", pad_field(val_11, 2)), field_style(state, 11)),
        Span::styled(format!(" [{}]", pad_field(val_12, 2)), field_style(state, 12)),
        Span::styled(format!(" [{}]", pad_field(val_13, 2)), field_style(state, 13)),
    ]);
    frame.render_widget(Paragraph::new(values), rows[1]);

    let hint = Line::from(vec![Span::raw("   YYYY    MM     DD     HH     MM")]);
    frame.render_widget(
        Paragraph::new(hint).style(Style::default().fg(Color::DarkGray)),
        rows[2],
    );
}

fn render_output_section(frame: &mut Frame, area: Rect, state: &AppState) {
    let block = Block::default()
        .title(" Output Configuration ")
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Blue));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(2),
        ])
        .split(inner);

    render_field(frame, rows[0], "Dir", 14, state);

    // Radio buttons for output mode
    let radio_text = if state.focus == 15 {
        Line::from(vec![
            Span::styled(" Mode: ", Style::default().fg(Color::DarkGray)),
            Span::styled(
                if state.output_mode == OutputMode::HivePartitioned {
                    " [●] Hive-partitioned "
                } else {
                    " [○] Hive-partitioned "
                },
                if state.output_mode == OutputMode::HivePartitioned && state.focus == 15 {
                    field_style(state, 15).fg(Color::Green)
                } else if state.focus == 15 {
                    field_style(state, 15)
                } else if state.output_mode == OutputMode::HivePartitioned {
                    Style::default().fg(Color::Green)
                } else {
                    Style::default().fg(Color::DarkGray)
                },
            ),
            Span::styled(
                if state.output_mode == OutputMode::Monolithic {
                    " [●] Monolithic "
                } else {
                    " [○] Monolithic "
                },
                if state.output_mode == OutputMode::Monolithic && state.focus == 15 {
                    field_style(state, 15).fg(Color::Green)
                } else if state.focus == 15 {
                    field_style(state, 15)
                } else if state.output_mode == OutputMode::Monolithic {
                    Style::default().fg(Color::Green)
                } else {
                    Style::default().fg(Color::DarkGray)
                },
            ),
        ])
    } else {
        Line::from(vec![
            Span::styled(" Mode: ", Style::default().fg(Color::DarkGray)),
            Span::styled(
                if state.output_mode == OutputMode::HivePartitioned {
                    " [●] Hive-partitioned "
                } else {
                    " [○] Hive-partitioned "
                },
                if state.output_mode == OutputMode::HivePartitioned {
                    Style::default().fg(Color::Green)
                } else {
                    Style::default().fg(Color::DarkGray)
                },
            ),
            Span::styled(
                if state.output_mode == OutputMode::Monolithic {
                    " [●] Monolithic "
                } else {
                    " [○] Monolithic "
                },
                if state.output_mode == OutputMode::Monolithic {
                    Style::default().fg(Color::Green)
                } else {
                    Style::default().fg(Color::DarkGray)
                },
            ),
        ])
    };
    frame.render_widget(Paragraph::new(radio_text), rows[1]);

    // Monolithic filename (only shown when monolithic mode)
    if state.output_mode == OutputMode::Monolithic {
        render_field(frame, rows[2], "Filename", 16, state);
    }
}

fn render_button_section(frame: &mut Frame, area: Rect, state: &AppState) {
    let start_style = if state.focus == 17 {
        Style::default()
            .fg(Color::Black)
            .bg(Color::Green)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default()
            .fg(Color::Green)
            .bg(Color::Black)
            .add_modifier(Modifier::BOLD)
    };
    let discover_style = if state.focus == 18 {
        Style::default()
            .fg(Color::Black)
            .bg(Color::Yellow)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default()
            .fg(Color::Yellow)
            .bg(Color::Black)
            .add_modifier(Modifier::BOLD)
    };
    let quit_style = if state.focus == 19 {
        Style::default()
            .fg(Color::Black)
            .bg(Color::Red)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default()
            .fg(Color::Red)
            .bg(Color::Black)
            .add_modifier(Modifier::BOLD)
    };

    let buttons = Line::from(vec![
        Span::styled(" [ Start Extract ] ", start_style),
        Span::raw("  "),
        Span::styled(" [ Discover ] ", discover_style),
        Span::raw("  "),
        Span::styled(" [ Quit ] ", quit_style),
    ]);
    frame.render_widget(
        Paragraph::new(buttons).alignment(Alignment::Center),
        area,
    );
}

fn render_field(frame: &mut Frame, area: Rect, label: &str, idx: usize, state: &AppState) {
    let value = state.field_value(idx);
    let fstyle = field_style(state, idx);
    let lstyle = label_style(state, idx);

    let text = Line::from(vec![
        Span::styled(format!(" {}: ", label), lstyle),
        Span::styled(format!("{} ", value), fstyle),
        Span::styled(" ", Style::default().fg(Color::DarkGray)),
    ]);
    frame.render_widget(Paragraph::new(text), area);
}

fn pad_field(val: &str, width: usize) -> String {
    if val.len() >= width {
        val[..width].to_string()
    } else {
        format!("{}{}", val, " ".repeat(width - val.len()))
    }
}

pub async fn handle_form_key(state: SharedState, key: KeyEvent) -> bool {
    let mut s = state.write().await;

    match key.code {
        crossterm::event::KeyCode::Tab => {
            let mut next = s.focus + 1;
            let max_fields = if s.output_mode == OutputMode::Monolithic { 19 } else { 18 };
            loop {
                if next >= max_fields {
                    next = 0;
                }
                if next >= 17 && next <= 19 {
                    break;
                }
                if s.focus_fits(next) {
                    break;
                }
                next += 1;
                if next == s.focus {
                    break;
                }
            }
            s.focus = next;
        }
        crossterm::event::KeyCode::Enter => {
            if s.focus < 17 {
                let mut next = s.focus + 1;
                let max_fields = if s.output_mode == OutputMode::Monolithic { 19 } else { 18 };
                loop {
                    if next >= max_fields {
                        next = 0;
                    }
                    if next >= 17 && next <= 19 {
                        break;
                    }
                    if s.focus_fits(next) {
                        break;
                    }
                    next += 1;
                    if next == s.focus {
                        break;
                    }
                }
                s.focus = next;
            }
        }
        crossterm::event::KeyCode::BackTab => {
            let max_fields = if s.output_mode == OutputMode::Monolithic { 19 } else { 18 };
            let mut prev = if s.focus == 0 { max_fields - 1 } else { s.focus - 1 };
            loop {
                if prev >= 17 && prev <= 19 {
                    break;
                }
                if s.focus_fits(prev) {
                    break;
                }
                prev = if prev == 0 { max_fields - 1 } else { prev - 1 };
                if prev == s.focus {
                    break;
                }
            }
            s.focus = prev;
        }
        crossterm::event::KeyCode::Char(c) => {
            let focus = s.focus;
            if focus < 17 {
                if s.is_number_field(focus) && !c.is_ascii_digit() {
                    return false;
                }
                let val = s.field_value_mut(focus);
                val.push(c);
            } else if focus == 15 && (c == ' ' || c == 'h' || c == 'm') {
                s.output_mode = match s.output_mode {
                    OutputMode::HivePartitioned => OutputMode::Monolithic,
                    OutputMode::Monolithic => OutputMode::HivePartitioned,
                };
            }
        }
        crossterm::event::KeyCode::Backspace => {
            let focus = s.focus;
            if focus < 17 {
                let val = s.field_value_mut(focus);
                val.pop();
            }
        }
        crossterm::event::KeyCode::Left => {
            if s.focus == 15 {
                s.output_mode = OutputMode::HivePartitioned;
            }
        }
        crossterm::event::KeyCode::Right => {
            if s.focus == 15 {
                s.output_mode = OutputMode::Monolithic;
            }
        }
        crossterm::event::KeyCode::Esc => {
            return true; // quit
        }
        _ => {}
    }

    // Check if source field just got focus and we should discover
    if s.focus == 3 && !s.bucket.is_empty() && s.sources.is_empty() && s.message.is_empty() {
        let msg = "Press [Discover] or fill bucket/prefix then Enter on Source";
        if s.message.is_empty() {
            s.message = msg.to_string();
        }
    }

    // Handle button actions from Enter key
    if key.code == crossterm::event::KeyCode::Enter {
        let focus = s.focus;
        if focus == 17 {
            // Start Extract - pass shared state ref too
            let shared = Arc::clone(&state);
            return start_extraction(&mut s, &shared).await;
        } else if focus == 18 {
            // Discover Sources
            let bucket = s.bucket.clone();
            let prefix = s.prefix.clone();
            let region = s.region.clone();
            let config_path = s.config_path.clone();
            let state_clone = Arc::clone(&state);
            drop(s);
            tokio::spawn(async move {
                discover_sources(state_clone, config_path, &bucket, &prefix, &region).await;
            });
            return false;
        } else if focus == 19 {
            return true; // Quit
        }
    }

    false
}

async fn start_extraction(state: &mut AppState, shared: &SharedState) -> bool {
    // Validate required fields
    if state.bucket.trim().is_empty() {
        state.message = "Error: Bucket is required".to_string();
        return false;
    }
    if state.source.trim().is_empty() {
        state.message = "Error: Source is required".to_string();
        return false;
    }
    if state.output_dir.trim().is_empty() {
        state.message = "Error: Output directory is required".to_string();
        return false;
    }

    if state.output_mode == OutputMode::Monolithic && state.mono_filename.trim().is_empty() {
        state.mono_filename = format!("{}.parquet", state.source.trim());
    }

    // Parse dates
    let start_year: i32 = match state.start_year.parse() {
        Ok(y) if y >= 1900 && y <= 2100 => y,
        _ => {
            state.message = "Error: Invalid start year (1900-2100)".to_string();
            return false;
        }
    };
    let start_month: u32 = match state.start_month.parse() {
        Ok(m) if (1..=12).contains(&m) => m,
        _ => {
            state.message = "Error: Invalid start month (1-12)".to_string();
            return false;
        }
    };
    let start_day: u32 = match state.start_day.parse() {
        Ok(d) if (1..=31).contains(&d) => d,
        _ => {
            state.message = "Error: Invalid start day (1-31)".to_string();
            return false;
        }
    };
    let _start_hour: u32 = match state.start_hour.parse() {
        Ok(h) if h <= 23 => h,
        _ => {
            state.message = "Error: Invalid start hour (0-23)".to_string();
            return false;
        }
    };
    let start_minute: u32 = match state.start_minute.parse() {
        Ok(m) if m <= 59 => m,
        _ => {
            state.message = "Error: Invalid start minute (0-59)".to_string();
            return false;
        }
    };
    let end_year: i32 = match state.end_year.parse() {
        Ok(y) if y >= 1900 && y <= 2100 => y,
        _ => {
            state.message = "Error: Invalid end year (1900-2100)".to_string();
            return false;
        }
    };
    let end_month: u32 = match state.end_month.parse() {
        Ok(m) if (1..=12).contains(&m) => m,
        _ => {
            state.message = "Error: Invalid end month (1-12)".to_string();
            return false;
        }
    };
    let end_day: u32 = match state.end_day.parse() {
        Ok(d) if (1..=31).contains(&d) => d,
        _ => {
            state.message = "Error: Invalid end day (1-31)".to_string();
            return false;
        }
    };
    let _end_hour: u32 = match state.end_hour.parse() {
        Ok(h) if h <= 23 => h,
        _ => {
            state.message = "Error: Invalid end hour (0-23)".to_string();
            return false;
        }
    };
    let end_minute: u32 = match state.end_minute.parse() {
        Ok(m) if m <= 59 => m,
        _ => {
            state.message = "Error: Invalid end minute (0-59)".to_string();
            return false;
        }
    };

    let start_date = match NaiveDate::from_ymd_opt(start_year, start_month, start_day) {
        Some(d) => d,
        None => {
            state.message = "Error: Invalid start date".to_string();
            return false;
        }
    };
    let end_date = match NaiveDate::from_ymd_opt(end_year, end_month, end_day) {
        Some(d) => d,
        None => {
            state.message = "Error: Invalid end date".to_string();
            return false;
        }
    };

    if end_date < start_date {
        state.message = "Error: End date must be >= start date".to_string();
        return false;
    }

    // Load config
    let config = match Config::from_file(&state.config_path) {
        Ok(c) => c,
        Err(e) => {
            state.message = format!("Error: Failed to load config: {e}");
            return false;
        }
    };

    // Build store and lister
    let endpoint = normalize_endpoint(&config.endpoint, config.use_ssl);
    let store = match object_store::aws::AmazonS3Builder::new()
        .with_bucket_name(&state.bucket)
        .with_region(&state.region)
        .with_endpoint(endpoint)
        .with_access_key_id(&config.key_id)
        .with_secret_access_key(&config.secret)
        .with_allow_http(!config.use_ssl)
        .with_virtual_hosted_style_request(config.url_style == "virtual")
        .build()
    {
        Ok(s) => Arc::new(s) as Arc<dyn ObjectStore>,
        Err(e) => {
            state.message = format!("Error: Failed to build S3 store: {e}");
            return false;
        }
    };

    let lister = match S3Lister::new(
        &config.endpoint,
        &state.bucket,
        &state.region,
        &config.key_id,
        &config.secret,
        config.url_style != "virtual",
        200,
    ) {
        Ok(l) => l,
        Err(e) => {
            state.message = format!("Error: Failed to build S3 lister: {e}");
            return false;
        }
    };

    // Setup progress state
    state.progress = crate::app::ProgressState::new();
    state.progress.phase = Phase::Listing;
    state.progress.push_log("Initializing extraction...");
    state.cancel.store(false, Ordering::Relaxed);

    let base_prefix = state.prefix.clone();
    let source = state.source.clone();
    let output_dir = state.output_dir.clone();
    let output_mode = state.output_mode;
    let mono_filename = state.mono_filename.clone();
    let cancel = Arc::clone(&state.cancel);

    let progress_state = Arc::clone(shared);

    state.message.clear();
    state.screen = crate::app::Screen::Progress;

    // Spawn extraction task
    let handle = tokio::spawn(async move {
        extract::run_extraction(
            store,
            lister,
            base_prefix,
            source,
            start_date,
            end_date,
            start_minute,
            end_minute,
            output_dir,
            output_mode,
            mono_filename,
            progress_state,
            cancel,
        )
        .await;
    });

    state.extract_handle = Some(handle);
    false
}

async fn discover_sources(
    state: SharedState,
    config_path: std::path::PathBuf,
    bucket: &str,
    prefix: &str,
    region: &str,
) {
    {
        let mut s = state.write().await;
        s.message = "Discovering sources...".to_string();
    }

    let config = match Config::from_file(&config_path) {
        Ok(c) => c,
        Err(e) => {
            let mut s = state.write().await;
            s.message = format!("Error: Config load failed: {e}");
            return;
        }
    };

    let lister = match S3Lister::new(
        &config.endpoint,
        bucket,
        region,
        &config.key_id,
        &config.secret,
        config.url_style != "virtual",
        200,
    ) {
        Ok(l) => l,
        Err(e) => {
            let mut s = state.write().await;
            s.message = format!("Error: Failed to create lister: {e}");
            return;
        }
    };

    match lister.discover_sources(prefix).await {
        Ok(sources) => {
            let mut s = state.write().await;
            if sources.is_empty() {
                s.message = "No sources found. Check your prefix.".to_string();
            } else {
                s.sources = sources.clone();
                if s.source.is_empty() {
                    s.source = sources[0].clone();
                }
                s.message = format!("✓ Found {} source(s): {}", sources.len(), sources.join(", "));
            }
        }
        Err(e) => {
            let mut s = state.write().await;
            s.message = format!("✗ Discovery failed: {e}");
        }
    }
}

fn normalize_endpoint(endpoint: &str, use_ssl: bool) -> String {
    if endpoint.contains("://") {
        endpoint.to_string()
    } else {
        let scheme = if use_ssl { "https" } else { "http" };
        format!("{scheme}://{endpoint}")
    }
}
