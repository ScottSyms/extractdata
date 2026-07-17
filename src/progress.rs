use crate::app::{AppState, Phase};

use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    prelude::Stylize,
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, Borders, Gauge, Paragraph},
    Frame,
};


pub fn render_progress(frame: &mut Frame, state: &AppState) {
    let area = frame.area();

    let main_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(1),
            Constraint::Length(3),
        ])
        .split(area);

    let header = Block::default()
        .borders(Borders::ALL)
        .title(" Extraction Progress ")
        .title_alignment(Alignment::Center)
        .border_style(Style::default().fg(Color::Cyan));
    frame.render_widget(header, main_layout[0]);

    let body = Block::default().borders(Borders::NONE);
    let body_area = body.inner(main_layout[1]);
    frame.render_widget(body, main_layout[1]);
    render_progress_body(frame, body_area, state);

    render_progress_footer(frame, main_layout[2], state);
}

const VISIBLE_LOG_LINES: usize = 6;

fn render_progress_body(frame: &mut Frame, area: Rect, state: &AppState) {
    let p = &state.progress;

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2),
            Constraint::Length(1),
            Constraint::Length(3),
            Constraint::Length(1),
            Constraint::Length(3),
            Constraint::Min(VISIBLE_LOG_LINES as u16 + 2),
        ])
        .split(area);

    // Phase + status
    let phase_clr = phase_color(&p.phase);
    let phase_label = phase_label_text(&p.phase);
    let phase_line = Line::from(vec![
        Span::styled(" Phase: ", Style::default().bold()),
        Span::styled(phase_label, Style::default().fg(phase_clr).add_modifier(Modifier::BOLD)),
    ]);
    frame.render_widget(Paragraph::new(phase_line), chunks[0]);

    // Current file
    let file_line = Line::from(vec![
        Span::styled(" File: ", Style::default().bold()),
        Span::raw(if p.current_file.is_empty() {
            "--"
        } else {
            &p.current_file
        }),
    ]);
    frame.render_widget(Paragraph::new(file_line), chunks[1]);

    // Progress gauge (by files)
    let file_pct = if p.total_files > 0 {
        p.files_processed as f64 / p.total_files as f64
    } else {
        0.0
    };
    let gauge_label = format!(
        " Files: {} / {} ({:.1}%)",
        fmt_number(p.files_processed),
        fmt_number(p.total_files),
        file_pct * 100.0
    );
    let gauge = Gauge::default()
        .block(Block::default())
        .gauge_style(
            Style::default()
                .fg(match &p.phase {
                    Phase::Idle => Color::Cyan,
                    Phase::Listing => Color::Yellow,
                    Phase::Extracting => Color::Green,
                    Phase::Done => Color::Green,
                    Phase::Cancelled => Color::Magenta,
                    Phase::Error(_) => Color::Red,
                })
                .bg(Color::DarkGray),
        )
        .ratio(file_pct.clamp(0.0, 1.0))
        .label(gauge_label);
    frame.render_widget(gauge, chunks[2]);

    // Data volume
    let bytes_pct = if p.bytes_total > 0 {
        p.bytes_processed as f64 / p.bytes_total as f64
    } else {
        0.0
    };
    let data_label = format!(
        " Data: {} / {} ({:.1}%)",
        fmt_bytes(p.bytes_processed),
        fmt_bytes(p.bytes_total),
        bytes_pct * 100.0
    );
    let data_gauge = Gauge::default()
        .block(Block::default())
        .gauge_style(Style::default().fg(Color::Blue).bg(Color::DarkGray))
        .ratio(bytes_pct.clamp(0.0, 1.0))
        .label(data_label);
    frame.render_widget(data_gauge, chunks[3]);

    // Stats
    let stats = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(chunks[4]);

    let left_stats = Text::from(vec![
        Line::from(vec![
            Span::styled(" Files found: ", Style::default().bold()),
            Span::raw(fmt_number(p.total_files)),
        ]),
        Line::from(vec![
            Span::styled(" Processed:  ", Style::default().bold()),
            Span::raw(fmt_number(p.files_processed)),
        ]),
        Line::from(vec![
            Span::styled(" Total size: ", Style::default().bold()),
            Span::raw(fmt_bytes(p.bytes_total)),
        ]),
    ]);
    frame.render_widget(Paragraph::new(left_stats), stats[0]);

    let right_stats = Text::from(vec![
        Line::from(vec![
            Span::styled(" Status: ", Style::default().bold()),
            Span::raw(match &p.phase {
                Phase::Idle => "Ready".into(),
                Phase::Listing => "Listing files...".into(),
                Phase::Extracting => format!("Processing {}", p.current_file),
                Phase::Done => "Complete ✓".into(),
                Phase::Cancelled => "Cancelled".into(),
                Phase::Error(msg) => format!("Error: {}", msg),
            }),
        ]),
        Line::from(vec![
            Span::styled(" Data:    ", Style::default().bold()),
            Span::raw(fmt_bytes(p.bytes_processed)),
        ]),
    ]);
    frame.render_widget(Paragraph::new(right_stats), stats[1]);

    // Status log
    render_log(frame, chunks[5], p);
}

fn render_log(frame: &mut Frame, area: Rect, p: &crate::app::ProgressState) {
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" ■ Status Log ")
        .title_alignment(Alignment::Left)
        .border_style(Style::default().fg(Color::Green).add_modifier(Modifier::BOLD));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let log_height = inner.height as usize;
    if log_height == 0 {
        return;
    }

    let lines: Vec<Line> = if p.log.is_empty() {
        vec![Line::from(Span::styled(
            " (waiting for activity...)",
            Style::default().fg(Color::DarkGray),
        ))]
    } else {
        let scroll = p.log_scroll.min(
            p.log.len().saturating_sub(log_height),
        );
        p.log
            .iter()
            .skip(scroll)
            .take(log_height)
            .map(|msg| Line::from(Span::raw(msg.clone())))
            .collect()
    };

    let log_para = Paragraph::new(Text::from(lines))
        .style(Style::default().fg(Color::White).bg(Color::Black));
    frame.render_widget(log_para, inner);
}

fn render_progress_footer(frame: &mut Frame, area: Rect, state: &AppState) {
    let help = match &state.progress.phase {
        Phase::Extracting | Phase::Listing => {
            Line::from(vec![
                Span::raw("↑/↓: scroll log  |  Press "),
                Span::styled("c", Style::default().bold().fg(Color::Red)),
                Span::raw(" to cancel  |  Press "),
                Span::styled("q", Style::default().bold()),
                Span::raw(" to quit"),
            ])
        }
        Phase::Done => Line::from(vec![
            Span::styled(" Extraction complete! ", Style::default().fg(Color::Green).bold()),
            Span::raw(" Press "),
            Span::styled("b", Style::default().bold()),
            Span::raw(" for form  |  Press "),
            Span::styled("q", Style::default().bold()),
            Span::raw(" to quit"),
        ]),
        Phase::Cancelled => Line::from(vec![
            Span::styled(" Extraction cancelled. ", Style::default().fg(Color::Magenta).bold()),
            Span::raw(" Press "),
            Span::styled("b", Style::default().bold()),
            Span::raw(" for form  |  Press "),
            Span::styled("q", Style::default().bold()),
            Span::raw(" to quit"),
        ]),
        Phase::Error(msg) => Line::from(vec![
            Span::styled(" Error: ", Style::default().fg(Color::Red).bold()),
            Span::styled(msg, Style::default().fg(Color::Red)),
            Span::raw("  Press "),
            Span::styled("b", Style::default().bold()),
            Span::raw(" for form  |  Press "),
            Span::styled("q", Style::default().bold()),
            Span::raw(" to quit"),
        ]),
        _ => Line::from(vec![
            Span::raw("Press "),
            Span::styled("q", Style::default().bold()),
            Span::raw(" to quit"),
        ]),
    };
    frame.render_widget(Paragraph::new(help), area);
}

fn phase_color(phase: &Phase) -> Color {
    match phase {
        Phase::Idle => Color::Cyan,
        Phase::Listing => Color::Yellow,
        Phase::Extracting => Color::Green,
        Phase::Done => Color::Green,
        Phase::Cancelled => Color::Magenta,
        Phase::Error(_) => Color::Red,
    }
}

fn phase_label_text(phase: &Phase) -> &'static str {
    match phase {
        Phase::Idle => "Idle",
        Phase::Listing => "Listing",
        Phase::Extracting => "Extracting",
        Phase::Done => "Done",
        Phase::Cancelled => "Cancelled",
        Phase::Error(_) => "Error",
    }
}

pub fn fmt_bytes(n: u64) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
    let mut size = n as f64;
    let mut unit_idx = 0;
    while size >= 1024.0 && unit_idx < UNITS.len() - 1 {
        size /= 1024.0;
        unit_idx += 1;
    }
    if unit_idx == 0 {
        format!("{} {}", n, UNITS[unit_idx])
    } else {
        format!("{:.1} {}", size, UNITS[unit_idx])
    }
}

fn fmt_number(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out.chars().rev().collect()
}

