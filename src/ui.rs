use ratatui::{
    backend::Backend,
    layout::{Constraint, Direction, Layout, Rect, Alignment},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{
        Block, Borders, BorderType, Cell, Paragraph, Row, Sparkline, Table,
        Tabs, Widget,
    },
    Frame,
};

use palette::{Srgb, IntoColor, Hsl};
use crate::app::{App, InputMode, SortColumn, Tab};
use chrono::{DateTime, Local};
use std::collections::VecDeque;

// --- Cyberpunk Color Palette ---
const COLOR_CYBER_BLUE: Color = Color::Rgb(26, 26, 78);    // Cold Blue
const COLOR_CYBER_PURPLE: Color = Color::Rgb(123, 47, 247); // Electric Purple
const COLOR_CYBER_MAGENTA: Color = Color::Rgb(233, 30, 156); // Magenta (Hot)
const COLOR_CYBER_ORANGE: Color = Color::Rgb(255, 110, 64); // Burning Orange
const COLOR_CPU: Color = COLOR_CYBER_BLUE; 
const COLOR_DIM: Color = Color::Rgb(80, 80, 100);
const COLOR_BG: Color = Color::Rgb(10, 10, 15);

// --- Color & Gradient Utilities ---

// --- Color & Gradient Utilities ---

fn lerp_f32(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

fn get_cyber_gradient(usage_pct: f32) -> Color {
    let usage = usage_pct.clamp(0.0, 100.0) / 100.0;
    if usage < 0.4 {
        let t = usage / 0.4;
        Color::Rgb(
            lerp_f32(26.0, 123.0, t) as u8,
            lerp_f32(26.0, 47.0, t) as u8,
            lerp_f32(78.0, 247.0, t) as u8,
        )
    } else if usage < 0.7 {
        let t = (usage - 0.4) / 0.3;
        Color::Rgb(
            lerp_f32(123.0, 233.0, t) as u8,
            lerp_f32(47.0, 30.0, t) as u8,
            lerp_f32(247.0, 156.0, t) as u8,
        )
    } else {
        let t = (usage - 0.7) / 0.3;
        Color::Rgb(
            lerp_f32(233.0, 255.0, t) as u8,
            lerp_f32(30.0, 110.0, t) as u8,
            lerp_f32(156.0, 64.0, t) as u8,
        )
    }
}

fn get_usage_gradient_color(percent: f32) -> Color {
    get_cyber_gradient(percent)
}

fn get_inline_gradient_spans(width: u16, percent: f32) -> Vec<Span<'static>> {
    let bar_width = width as usize;
    let filled = (percent / 100.0 * bar_width as f32) as usize;
    
    let mut spans = Vec::with_capacity(bar_width);
    for i in 0..filled {
        let p = i as f32 / bar_width as f32;
        let color = get_cyber_gradient(p * 100.0);
        spans.push(Span::styled("█", Style::default().fg(color)));
    }
    let empty_len = bar_width.saturating_sub(filled);
    if empty_len > 0 {
        spans.push(Span::styled("░".repeat(empty_len), Style::default().fg(Color::Rgb(40, 40, 40))));
    }
    spans
}

// --- List Fading Effect (btop-style) ---

/// Calculate fade factor for bottom rows of scrollable lists
/// Returns a value between 0.0 (fully faded) and 1.0 (no fade)
/// fade_rows: number of rows from bottom to apply fade
fn calculate_fade_factor(row_index: usize, total_visible: usize, fade_rows: usize) -> f32 {
    if total_visible <= fade_rows {
        return 1.0; // Don't fade if list is too short
    }
    
    let fade_start = total_visible.saturating_sub(fade_rows);
    if row_index < fade_start {
        1.0 // No fade for rows above fade zone
    } else {
        let fade_position = row_index - fade_start;
        let fade_progress = fade_position as f32 / fade_rows as f32;
        1.0 - (fade_progress * 0.7) // Fade from 1.0 to 0.3 (not completely invisible)
    }
}

// --- Braille Rendering ---

fn get_braille_char(dots: [[bool; 2]; 4]) -> char {
    let mut offset = 0u8;
    if dots[0][0] { offset |= 1; }
    if dots[1][0] { offset |= 2; }
    if dots[2][0] { offset |= 4; }
    if dots[0][1] { offset |= 8; }
    if dots[1][1] { offset |= 16; }
    if dots[2][1] { offset |= 32; }
    if dots[3][0] { offset |= 64; }
    if dots[3][1] { offset |= 128; }
    std::char::from_u32(0x2800 + offset as u32).unwrap_or(' ')
}

fn draw_braille_chart(f: &mut Frame, area: Rect, data: &VecDeque<f64>, color: Color, max_val: f64) {
    if area.width == 0 || area.height == 0 || data.is_empty() { return; }
    let w = area.width as usize;
    let h = area.height as usize;
    let px_w = w * 2;
    let px_h = h * 4;
    let history_slice: Vec<f64> = data.iter().rev().take(px_w).cloned().collect();
    let mut pixels = vec![vec![false; px_w]; px_h];
    for (x, &val) in history_slice.iter().rev().enumerate() {
        if x >= px_w { break; }
        let normalized = (val / max_val.max(1.0)) * (px_h as f64 - 1.0);
        let y_px = (px_h as i32 - 1 - normalized as i32).clamp(0, px_h as i32 - 1) as usize;
        pixels[y_px][x] = true;
        for yy in y_px+1..px_h { pixels[yy][x] = true; }
    }
    for row in 0..h {
        let mut line = String::with_capacity(w);
        for col in 0..w {
            let mut dots = [[false; 2]; 4];
            for r in 0..4 {
                for c in 0..2 {
                    if pixels[row * 4 + r][col * 2 + c] { dots[r][c] = true; }
                }
            }
            line.push(get_braille_char(dots));
        }
        f.render_widget(Paragraph::new(line).style(Style::default().fg(color)), Rect::new(area.x, area.y + row as u16, area.width, 1));
    }
}


fn draw_gradient_border(f: &mut Frame, area: Rect, title: &str, title_color: Color) {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(COLOR_DIM))
        .title(Span::styled(format!(" {} ", title), Style::default().fg(title_color).add_modifier(Modifier::BOLD)));
    f.render_widget(block, area);

    // Overwrite border characters with gradient colors
    if area.width < 2 || area.height < 2 { return; }

    let width = area.width;
    let height = area.height;

    // Top border
    for x in 0..width {
        let p = x as f32 / width.max(1) as f32;
        let color = get_cyber_gradient(p * 100.0);
        let symbol = if x == 0 { "╭" } else if x == width - 1 { "╮" } else { "─" };
        
        // Don't overwrite title area (approx middle)
        let title_len = title.len() as u16 + 4;
        let title_start = (width / 2).saturating_sub(title_len / 2);
        if x < title_start || x >= title_start + title_len {
            let (lx, ly) = (area.left() + x, area.top());
            if let Some(cell) = f.buffer_mut().cell_mut((lx, ly)) {
                cell.set_symbol(symbol);
                cell.set_style(Style::default().fg(color));
            }
        }
    }

    // Bottom border
    for x in 0..width {
        let p = x as f32 / width.max(1) as f32;
        let color = get_cyber_gradient(p * 100.0);
        let symbol = if x == 0 { "╰" } else if x == width - 1 { "╯" } else { "─" };
        let (lx, ly) = (area.left() + x, area.bottom().saturating_sub(1));
        if let Some(cell) = f.buffer_mut().cell_mut((lx, ly)) {
            cell.set_symbol(symbol);
            cell.set_style(Style::default().fg(color));
        }
    }

    // Left border
    for y in 1..height.saturating_sub(1) {
        let color = get_cyber_gradient(0.0); 
        let (lx, ly) = (area.left(), area.top() + y);
        if let Some(cell) = f.buffer_mut().cell_mut((lx, ly)) {
            cell.set_symbol("│");
            cell.set_style(Style::default().fg(color));
        }
    }

    // Right border
    for y in 1..height.saturating_sub(1) {
        let color = get_cyber_gradient(100.0); 
        let (lx, ly) = (area.right().saturating_sub(1), area.top() + y);
        if let Some(cell) = f.buffer_mut().cell_mut((lx, ly)) {
            cell.set_symbol("│");
            cell.set_style(Style::default().fg(color));
        }
    }
}

fn draw_custom_gradient_gauge(f: &mut Frame, area: Rect, title: &str, percent: f32, label: &str) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Length(1)])
        .split(area);

    // Title & Label
    let title_line = Line::from(vec![
        Span::styled(format!(" {} ", title), Style::default().fg(COLOR_DIM)),
        Span::styled(label, Style::default().fg(Color::White).add_modifier(Modifier::BOLD)),
    ]);
    f.render_widget(Paragraph::new(title_line), chunks[0]);

    // Progress Bar
    let bar_width = chunks[1].width as usize;
    let filled = (percent / 100.0 * bar_width as f32) as usize;
    
    let mut spans = Vec::with_capacity(filled + 1);
    for i in 0..filled {
        let p = i as f32 / bar_width.max(1) as f32;
        let color = get_cyber_gradient(p * 100.0);
        spans.push(Span::styled("█", Style::default().fg(color)));
    }
    let empty_len = bar_width.saturating_sub(filled);
    if empty_len > 0 {
        spans.push(Span::styled("░".repeat(empty_len), Style::default().fg(Color::Rgb(30, 30, 30))));
    }
    
    Paragraph::new(Line::from(spans)).render(chunks[1], f.buffer_mut());
}

fn make_gradient_line(text: &str, start_hue: f32, end_hue: f32) -> Line<'_> {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let spans: Vec<Span> = chars.iter().enumerate().map(|(i, &c)| {
        let percent = i as f32 / n.max(1) as f32;
        let hue = start_hue + (end_hue - start_hue) * percent;
        let color: Srgb = Hsl::new(hue, 0.8, 0.6).into_color();
        let (r, g, b) = color.into_components();
        Span::styled(c.to_string(), Style::default().fg(Color::Rgb((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8)))
    }).collect();
    Line::from(spans)
}

// --------------------------------

pub fn draw<B: Backend>(f: &mut Frame, app: &mut App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(0), Constraint::Length(1)])
        .split(f.area());

    // Paint background
    f.render_widget(Block::default().style(Style::default().bg(COLOR_BG)), f.area());

    draw_tabs(f, app, chunks[0]);

    match app.active_tab {
        Tab::Dashboard => draw_dashboard(f, app, chunks[1]),
        Tab::Sensors => draw_sensors(f, app, chunks[1]),
        Tab::Gpu => draw_gpu_tab(f, app, chunks[1]),
        Tab::Power => draw_power_tab(f, app, chunks[1]),
        Tab::Network => draw_network_tab(f, app, chunks[1]),
        Tab::Disks => draw_disks(f, app, chunks[1]),
        Tab::Processes => draw_processes(f, app, chunks[1]),
        Tab::Services => draw_services_tab(f, app, chunks[1]),
        Tab::Boot => draw_boot_tab(f, app, chunks[1]),
    }
    
    draw_status_bar(f, app, chunks[2]);

    if app.show_modal {
        draw_modal(f, app);
    }
}

fn draw_modal(f: &mut Frame, app: &mut App) {
    let area = f.area();
    let modal_area = centered_rect(60, 40, area);
    f.render_widget(ratatui::widgets::Clear, modal_area);
    
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Double)
        .border_style(Style::default().fg(COLOR_CYBER_MAGENTA))
        .title(Span::styled(" Detailed System Analysis ", Style::default().fg(COLOR_CYBER_MAGENTA).add_modifier(Modifier::BOLD)));
    f.render_widget(block, modal_area);

    let inner = modal_area.inner(ratatui::layout::Margin { vertical: 1, horizontal: 1 });
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(0), Constraint::Length(1)])
        .split(inner);

    f.render_widget(Paragraph::new(vec![
        Line::from(vec![
            Span::styled(" CPU Model:  ", Style::default().fg(COLOR_DIM)),
            Span::styled(&app.stats.cpu_brand, Style::default().fg(Color::White)),
        ]),
        Line::from(vec![
            Span::styled(" Hostname:   ", Style::default().fg(COLOR_DIM)),
            Span::styled(&app.monitor_static.hostname, Style::default().fg(Color::White)),
        ]),
    ]), chunks[0]);

    if let Ok(sensor_data) = &app.stats.sensor_data_result {
        let mut rows = Vec::new();
        for (name, &temp) in &sensor_data.temperatures {
            rows.push(Row::new(vec![
                Cell::from(name.to_string()).style(Style::default().fg(COLOR_DIM)),
                Cell::from(format!("{:.1}°C", temp)).style(Style::default().fg(get_cyber_gradient(temp * 1.5))), // scale color
            ]));
        }
        let table = Table::new(rows, [Constraint::Percentage(70), Constraint::Percentage(30)]);
        f.render_widget(table, chunks[1]);
    } else {
        f.render_widget(Paragraph::new(" No detailed sensor data available. ").style(Style::default().fg(COLOR_DIM)), chunks[1]);
    }

    f.render_widget(Paragraph::new(" Press 'm' or 'Esc' to close ").alignment(Alignment::Center).style(Style::default().fg(COLOR_DIM).add_modifier(Modifier::ITALIC)), chunks[2]);
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}


fn draw_tabs(f: &mut Frame, app: &mut App, area: Rect) {
    let titles = vec![
        Line::from(vec![Span::raw("  "), Span::raw("Dash ")]),
        Line::from(vec![Span::raw(" 🌡 "), Span::raw("Sensors ")]),
        Line::from(vec![Span::raw("  "), Span::raw("GPU ")]),
        Line::from(vec![Span::raw(" ⚡ "), Span::raw("Power ")]),
        Line::from(vec![Span::raw(" 󰙄 "), Span::raw("Net ")]),
        Line::from(vec![Span::raw(" 󰋊 "), Span::raw("Disks ")]),
        Line::from(vec![Span::raw("  "), Span::raw("Procs ")]),
        Line::from(vec![Span::raw(" ⎆ "), Span::raw("Svcs ")]), // Changed icon
        Line::from(vec![Span::raw(" 󰤄 "), Span::raw("Boot ")]), // Changed icon
    ];
    let tabs = Tabs::new(titles)
        .block(Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(COLOR_DIM))
            .title(Span::styled(" IronSight v0.5.0 ", Style::default().fg(COLOR_CPU).add_modifier(Modifier::BOLD))))
        .highlight_style(Style::default().fg(Color::White).bg(Color::Rgb(50, 55, 75)).add_modifier(Modifier::BOLD)) // Ultra-muted Slate bg
        .select(app.active_tab as usize)
        .divider(Span::styled("│", Style::default().fg(COLOR_DIM).add_modifier(Modifier::DIM)));
    f.render_widget(tabs, area);
}

fn draw_status_bar(f: &mut Frame, app: &mut App, area: Rect) {
    let mut help_text = match app.active_tab {
        Tab::Processes => " [q] Quit [k] Kill [/] Search [F1-F4] Sort ",
        Tab::Disks if app.disk_details_index.is_some() => " [Esc] Back [Enter] Open [Up/Down] Nav ",
        Tab::Disks => " [Enter] Browse [Up/Down] Nav ",
        Tab::Services => " [/] Search [s] Start [t] Stop [r] Restart ",
        Tab::Boot => " [Up/Down] Nav [Impact Analysis] ",
        _ => " [q] Quit [Tab] Next Tab ",
    };
    
    if app.input_mode == InputMode::Editing {
        help_text = " [Esc/Enter] Done editing ";
    }

    let status = Paragraph::new(help_text)
        .style(Style::default().fg(Color::DarkGray).bg(Color::Black));
    f.render_widget(status, area);
}



fn draw_dashboard(f: &mut Frame, app: &mut App, area: Rect) {
    let width = f.area().width;
    
    // Adaptive Layout Logic
    if width < 80 {
        // Compact Mode: Stacked vertically, focus on core metrics
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(12), // CPU
                Constraint::Length(10), // Mem
                Constraint::Min(0),     // Net
            ])
            .split(area);
        draw_cpu_box(f, app, chunks[0]);
        draw_memory_box(f, app, chunks[1]);
        draw_network_box(f, app, chunks[2]);
    } else if width > 130 {
        // Widescreen Mode: Expanded views with history panel
        let chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Percentage(70), // Main
                Constraint::Percentage(30), // History/Side
            ])
            .split(area);
        
        let main_v = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Percentage(60), Constraint::Percentage(40)])
            .split(chunks[0]);
            
        let top_row = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
            .split(main_v[0]);
            
        draw_cpu_box(f, app, top_row[0]);
        draw_memory_box(f, app, top_row[1]);
        draw_network_box(f, app, main_v[1]);
        draw_system_info_box(f, app, chunks[1]);
    } else {
        // Normal Mode
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Percentage(50), // CPU & Mem
                Constraint::Percentage(35), // Network
                Constraint::Percentage(15), // System Info
            ])
            .split(area);

        let top_row = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(60), Constraint::Percentage(40)])
            .split(chunks[0]);

        draw_cpu_box(f, app, top_row[0]);
        draw_memory_box(f, app, top_row[1]);
        draw_network_box(f, app, chunks[1]);
        draw_system_info_box(f, app, chunks[2]);
    }
}

fn draw_cpu_box(f: &mut Frame, app: &mut App, area: Rect) {
    let cpu_avg: f32 = if !app.stats.cpu_usage.is_empty() {
        app.stats.cpu_usage.iter().sum::<f32>() / app.stats.cpu_usage.len() as f32
    } else {
        0.0
    };

    draw_gradient_border(f, area, "CPU", COLOR_CYBER_BLUE);
    let inner_area = Rect::new(area.x + 1, area.y + 1, area.width.saturating_sub(2), area.height.saturating_sub(2));
    
    // Auto-adjust constraints based on width
    let constraints = if area.width > 40 {
        [Constraint::Percentage(40), Constraint::Percentage(60)]
    } else {
        [Constraint::Percentage(100), Constraint::Percentage(0)]
    };
    
    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints(constraints)
        .split(inner_area);

    // Left side: Per-core bars
    let core_count = app.stats.cpu_usage.len();
    if core_count > 0 && chunks[0].width > 0 {
        let rows: Vec<Row> = app.stats.cpu_usage.iter().enumerate().map(|(i, &usage)| {
            let bar_width = (chunks[0].width as usize).saturating_sub(8); 
            let filled = (usage / 100.0 * bar_width as f32) as usize;
            let mut spans = Vec::with_capacity(filled + 1);
            for j in 0..filled {
                let p = j as f32 / bar_width.max(1) as f32;
                spans.push(Span::styled("█", Style::default().fg(get_cyber_gradient(p * 100.0))));
            }
            let empty_len = bar_width.saturating_sub(filled);
            if empty_len > 0 {
                spans.push(Span::styled("░".repeat(empty_len), Style::default().fg(Color::Rgb(30, 30, 30))));
            }
            spans.push(Span::styled(format!(" {:>3.0}%", usage), Style::default().fg(get_cyber_gradient(usage)).add_modifier(Modifier::BOLD)));

            Row::new(vec![
                Cell::from(format!("{:>2}", i)).style(Style::default().fg(COLOR_DIM)),
                Cell::from(Line::from(spans)),
            ])
        }).collect();

        let table = Table::new(rows, [Constraint::Length(3), Constraint::Min(0)])
            .column_spacing(1);
        f.render_widget(table, chunks[0]);
    }

    // Right side: Braille Waveform
    if chunks[1].width > 0 {
        let right_v = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(3), Constraint::Min(0)])
            .split(chunks[1]);

        draw_custom_gradient_gauge(f, right_v[0], "Overall", cpu_avg, &format!("{:.1}%", cpu_avg));
        
        if let Some(history) = app.cpu_history.first() {
            draw_braille_chart(f, right_v[1], history, COLOR_CYBER_BLUE, 100.0);
        }
    }
}

fn draw_memory_box(f: &mut Frame, app: &mut App, area: Rect) {
    let mem_percent = (app.stats.mem_used as f64 / app.stats.mem_total.max(1) as f64) * 100.0;
    let swap_percent = if app.stats.swap_total > 0 {
        (app.stats.swap_used as f64 / app.stats.swap_total as f64) * 100.0
    } else {
         0.0
    };

    draw_gradient_border(f, area, "MEMORY", COLOR_CYBER_PURPLE);
    let inner = Rect::new(area.x + 1, area.y + 1, area.width.saturating_sub(2), area.height.saturating_sub(2));
    let v_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Length(3), Constraint::Min(0)])
        .split(inner);

    draw_custom_gradient_gauge(f, v_chunks[0], "RAM", mem_percent as f32, &format!("{:.1}%", mem_percent));
    draw_custom_gradient_gauge(f, v_chunks[1], "SWAP", swap_percent as f32, &format!("{:.1}%", swap_percent));

    // Braille chart for Memory history
    draw_braille_chart(f, v_chunks[2], &app.mem_history, COLOR_CYBER_PURPLE, 100.0);
}

fn draw_network_box(f: &mut Frame, app: &mut App, area: Rect) {
    let rx_speed = app.net_rx_history.back().cloned().unwrap_or(0.0);
    let tx_speed = app.net_tx_history.back().cloned().unwrap_or(0.0);

    fn format_speed(bytes_per_sec: f64) -> String {
        if bytes_per_sec > 1024.0 * 1024.0 {
            format!("{:.1} MiB/s", bytes_per_sec / (1024.0 * 1024.0))
        } else if bytes_per_sec > 1024.0 {
            format!("{:.1} KiB/s", bytes_per_sec / 1024.0)
        } else {
            format!("{:.0} B/s", bytes_per_sec)
        }
    }

    draw_gradient_border(f, area, "NETWORK", COLOR_CYBER_ORANGE);
    let inner = Rect::new(area.x + 1, area.y + 1, area.width.saturating_sub(2), area.height.saturating_sub(2));
    let h_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(inner);

    // Down
    let rx_v = Layout::default().direction(Direction::Vertical).constraints([Constraint::Length(1), Constraint::Min(0)]).split(h_chunks[0]);
    f.render_widget(Paragraph::new(Line::from(vec![
        Span::styled(" ▼ DOWN: ", Style::default().fg(COLOR_CYBER_BLUE)),
        Span::styled(format_speed(rx_speed), Style::default().fg(COLOR_CYBER_ORANGE).add_modifier(Modifier::BOLD)),
    ])), rx_v[0]);
    draw_braille_chart(f, rx_v[1], &app.net_rx_history, COLOR_CYBER_BLUE, 1024.0 * 1024.0); // Focus on 1MB/s scale, but it auto-scales loosely

    // Up
    let tx_v = Layout::default().direction(Direction::Vertical).constraints([Constraint::Length(1), Constraint::Min(0)]).split(h_chunks[1]);
    f.render_widget(Paragraph::new(Line::from(vec![
        Span::styled(" ▲ UP:   ", Style::default().fg(COLOR_CYBER_MAGENTA)),
        Span::styled(format_speed(tx_speed), Style::default().fg(COLOR_CYBER_ORANGE).add_modifier(Modifier::BOLD)),
    ])), tx_v[0]);
    draw_braille_chart(f, tx_v[1], &app.net_tx_history, COLOR_CYBER_MAGENTA, 1024.0 * 1024.0);
}

fn draw_system_info_box(f: &mut Frame, app: &mut App, area: Rect) {
    let load = app.stats.load_avg;
    let uptime_secs = app.stats.uptime;
    let days = uptime_secs / 86400;
    let hours = (uptime_secs % 86400) / 3600;
    let mins = (uptime_secs % 3600) / 60;
    
    let info_text = vec![
        Line::from(vec![
            Span::styled("CPU: ", Style::default().fg(COLOR_DIM).add_modifier(Modifier::DIM)),
            Span::styled(&app.stats.cpu_brand, Style::default().fg(Color::White).add_modifier(Modifier::BOLD)),
        ]),
        Line::from(vec![
            Span::styled("Load: ", Style::default().fg(COLOR_DIM).add_modifier(Modifier::DIM)),
            Span::styled(format!("{:.2} {:.2} {:.2}", load.0, load.1, load.2), Style::default().fg(get_cyber_gradient(load.0 as f32 * 20.0))),
        ]),
        Line::from(vec![
            Span::styled("Host: ", Style::default().fg(COLOR_DIM).add_modifier(Modifier::DIM)),
            Span::styled(sysinfo::System::host_name().unwrap_or_default(), Style::default().fg(Color::Cyan)),
             Span::styled(" | ", Style::default().fg(COLOR_DIM)),
            Span::styled("OS: ", Style::default().fg(COLOR_DIM).add_modifier(Modifier::DIM)),
            Span::styled(sysinfo::System::name().unwrap_or_default(), Style::default().fg(Color::Blue)),
        ]),
        Line::from(vec![
            Span::styled("Uptime: ", Style::default().fg(COLOR_DIM).add_modifier(Modifier::DIM)),
            Span::styled(format!("{}d {}h {}m", days, hours, mins), Style::default().fg(Color::Yellow)),
        ]),
    ];

    let p = Paragraph::new(info_text)
        .block(Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(COLOR_DIM))
            .title(" SYSTEM "))
        .alignment(Alignment::Left)
        .wrap(ratatui::widgets::Wrap { trim: true });
    f.render_widget(p, area);
}

fn draw_sensors(f: &mut Frame, app: &mut App, area: Rect) {
    draw_gradient_border(f, area, "SENSORS", Color::Yellow);
    let inner = Rect::new(area.x + 1, area.y + 1, area.width.saturating_sub(2), area.height.saturating_sub(2));
    
    let content_area = inner;

    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(60), Constraint::Percentage(40)])
        .split(content_area);

    if let Ok(data) = app.stats.sensor_data_result.as_ref() {
        // --- 1. Temperature Lists ---
        // Categorize temps
        let mut cpu_temps: Vec<(&String, &f32)> = Vec::new();
        let mut gpu_temps: Vec<(&String, &f32)> = Vec::new();
        let mut other_temps: Vec<(&String, &f32)> = Vec::new();

        for (name, val) in &data.temperatures {
            let n_lower = name.to_lowercase();
            if n_lower.contains("cpu") || n_lower.contains("core") || n_lower.contains("ccd") || n_lower.contains("package") {
                cpu_temps.push((name, val));
            } else if n_lower.contains("gpu") || n_lower.contains("nvidia") || n_lower.contains("amd") {
                gpu_temps.push((name, val));
            } else {
                other_temps.push((name, val));
            }
        }

        // Sort helper
        fn sort_sensors(sensors: &mut Vec<(&String, &f32)>) {
            sensors.sort_by(|a, b| {
                // "Package" always first
                if a.0.contains("Package") { return std::cmp::Ordering::Less; }
                if b.0.contains("Package") { return std::cmp::Ordering::Greater; }
                
                // Try sensitive numeric sort for "Core #X"
                // Extract numbers
                fn extract_num(s: &str) -> Option<u32> {
                    s.chars().skip_while(|c| !c.is_numeric()).take_while(|c| c.is_numeric()).collect::<String>().parse().ok()
                }
                
                let num_a = extract_num(a.0);
                let num_b = extract_num(b.0);
                
                if let (Some(na), Some(nb)) = (num_a, num_b) {
                     if a.0.starts_with("Core") && b.0.starts_with("Core") {
                         return na.cmp(&nb);
                     }
                }
                
                alphanumeric_sort::compare_str(a.0, b.0)
            });
        }

        sort_sensors(&mut cpu_temps);
        sort_sensors(&mut gpu_temps);
        sort_sensors(&mut other_temps);

        // Build flat list with Headers
        let mut display_rows = Vec::new();
        
        let header_style = Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD | Modifier::UNDERLINED);

        if !cpu_temps.is_empty() {
             display_rows.push(Row::new(vec![Cell::from(" CPU SENSORS").style(header_style), Cell::from("")]));
             for (name, &val) in &cpu_temps {
                 let color = get_cyber_gradient(val);
                 display_rows.push(Row::new(vec![
                    Cell::from(format!("  {}", name)).style(Style::default().fg(COLOR_DIM)), 
                    Cell::from(format!("{:.1}°C", val)).style(Style::default().fg(color).add_modifier(Modifier::BOLD))
                 ]));
             }
             display_rows.push(Row::new(vec![Cell::from(""), Cell::from("")])); // spacer
        }

        if !gpu_temps.is_empty() {
             display_rows.push(Row::new(vec![Cell::from(" GPU SENSORS").style(header_style), Cell::from("")]));
             for (name, &val) in &gpu_temps {
                 let color = get_cyber_gradient(val);
                 display_rows.push(Row::new(vec![
                    Cell::from(format!("  {}", name)).style(Style::default().fg(Color::White)), 
                    Cell::from(format!("{:.1}°C", val)).style(Style::default().fg(color).add_modifier(Modifier::BOLD))
                 ]));
             }
             display_rows.push(Row::new(vec![Cell::from(""), Cell::from("")])); // spacer
        }
        
        if !other_temps.is_empty() {
             display_rows.push(Row::new(vec![Cell::from(" OTHER SENSORS").style(header_style), Cell::from("")]));
             for (name, &val) in &other_temps {
                 let color = get_cyber_gradient(val);
                 display_rows.push(Row::new(vec![
                    Cell::from(format!("  {}", name)).style(Style::default().fg(Color::White)), 
                    Cell::from(format!("{:.1}°C", val)).style(Style::default().fg(color).add_modifier(Modifier::BOLD))
                 ]));
             }
        }
        
        // Handle scrolling
        let rows_height = chunks[0].height as usize;
        let visible_rows: Vec<Row> = display_rows.into_iter().skip(app.selected_index).take(rows_height).collect();

        let temp_table = Table::new(visible_rows, [Constraint::Percentage(70), Constraint::Percentage(30)])
            .block(Block::default().borders(Borders::RIGHT).border_style(Style::default().fg(COLOR_DIM)));
        f.render_widget(temp_table, chunks[0]);

        // --- 2. Fans Table (Animated + Gauge) ---
        let mut fan_rows = Vec::new();
        let mut sorted_fans: Vec<(&String, &u32)> = data.fans.iter().collect();
        sorted_fans.sort_by(|a, b| a.0.cmp(b.0));

        // Animation frame based on uptime (ticks approx every 1-2s in app, but uptime is seconds)
        // We really want sub-second animation but app usually ticks 1Hz. 
        // We can just use uptime % 4
        let spinner = ["⣾", "⣽", "⣻", "⢿", "⡿", "⣟", "⣯", "⣷"]; // Dot spinner
        let frame = (app.stats.uptime * 5) as usize % spinner.len();
        let spin_char = spinner[frame];

        if sorted_fans.is_empty() {
             fan_rows.push(Row::new(vec![
                Cell::from("No fans detected").style(Style::default().fg(COLOR_DIM)),
                Cell::from("--"),
            ]));
        } else {
             for (name, &rpm) in sorted_fans {
                // Determine icon color based on RPM
                let fan_color = if rpm > 3500 { Color::Rgb(200, 80, 80) } 
                                else if rpm > 1500 { Color::Rgb(200, 200, 80) } 
                                else if rpm > 0 { Color::Rgb(80, 200, 80) } 
                                else { Color::Rgb(40, 40, 40) };
                
                let icon = if rpm > 0 {
                    Span::styled(format!(" {} ", spin_char), Style::default().fg(fan_color))
                } else {
                    Span::styled(" ⏹ ", Style::default().fg(Color::Rgb(40, 40, 40)))
                };
                
                let rpm_color = get_cyber_gradient(rpm as f32 / 50.0);
                let mut bar_spans = get_inline_gradient_spans(10, (rpm as f32 / 5000.0 * 100.0).clamp(0.0, 100.0));
                bar_spans.push(Span::styled(format!(" {:>4} RPM", rpm), Style::default().fg(rpm_color).add_modifier(Modifier::BOLD)));

                fan_rows.push(Row::new(vec![
                    Cell::from(Line::from(vec![
                        icon,
                        Span::styled(name.to_string(), Style::default().fg(COLOR_DIM).add_modifier(Modifier::DIM))
                    ])),
                    Cell::from(Line::from(bar_spans)),
                ]));
            }
        }
        
        // Add Voltages/Powers/Clocks to the Right Side as well?
        // Let's add sections.
        
        // -- Powers --
        if !data.powers.is_empty() {
            fan_rows.push(Row::new(vec![Cell::from("⚡ POWER").style(header_style), Cell::from("")]));
            let mut sorted_powers: Vec<_> = data.powers.iter().collect();
            sorted_powers.sort_by(|a, b| a.0.cmp(b.0));
            for (name, val) in sorted_powers {
                 fan_rows.push(Row::new(vec![
                    Cell::from(format!("  {}", name)).style(Style::default().fg(Color::White)), 
                    Cell::from(format!("{:.1} W", val)).style(Style::default().fg(Color::Cyan))
                 ]));
            }
        }

        // -- Voltages --
        if !data.voltages.is_empty() {
            fan_rows.push(Row::new(vec![Cell::from(" VOLTAGES").style(header_style), Cell::from("")]));
            let mut sorted_voltages: Vec<_> = data.voltages.iter().collect();
            sorted_voltages.sort_by(|a, b| a.0.cmp(b.0));
            for (name, val) in sorted_voltages {
                 fan_rows.push(Row::new(vec![
                    Cell::from(format!("  {}", name)).style(Style::default().fg(Color::White)), 
                    Cell::from(format!("{:.3} V", val)).style(Style::default().fg(Color::Magenta))
                 ]));
            }
        }

        // -- Clocks --
        if !data.clocks.is_empty() {
            fan_rows.push(Row::new(vec![Cell::from(" CLOCKS").style(header_style), Cell::from("")]));
            let mut sorted_clocks: Vec<_> = data.clocks.iter().collect();
            sorted_clocks.sort_by(|a, b| alphanumeric_sort::compare_str(a.0, b.0));
            for (name, val) in sorted_clocks {
                // Filter out non-core clocks if list is huge? 
                // Showing all for now as requested.
                 fan_rows.push(Row::new(vec![
                    Cell::from(format!("  {}", name)).style(Style::default().fg(Color::White)), 
                    Cell::from(format!("{} MHz", val)).style(Style::default().fg(Color::Green))
                 ]));
            }
        }

        let fan_table = Table::new(fan_rows, [Constraint::Percentage(60), Constraint::Percentage(40)])
            .header(Row::new(vec!["Sensor", "Value"]).style(Style::default().fg(COLOR_DIM).add_modifier(Modifier::UNDERLINED)))
            .block(Block::default().title(" FANS & PARAMETERS ").borders(Borders::TOP)) // Separate title block look
            .column_spacing(1);
        f.render_widget(fan_table, chunks[1]);
    } else {
        let msg = Paragraph::new("Waiting for sensor data...")
            .style(Style::default().fg(COLOR_DIM))
            .alignment(Alignment::Center);
        f.render_widget(msg, inner);
    }
}

fn draw_disks(f: &mut Frame, app: &mut App, area: Rect) {
    if let Some(_idx) = app.disk_details_index {
        draw_file_browser(f, app, area);
    } else {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Min(0),
                Constraint::Length(10), // Performance Waves
            ])
            .split(area);

        draw_disk_list(f, app, chunks[0]);
        draw_disk_performance(f, app, chunks[1]);
    }
}

fn draw_disk_performance(f: &mut Frame, app: &mut App, area: Rect) {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(COLOR_DIM))
        .title(Span::styled(" 󰓅 DISK PERFORMANCE & LATENCY ", Style::default().fg(COLOR_CPU).add_modifier(Modifier::BOLD)));
    
    let inner = block.inner(area);
    f.render_widget(block, area);

    if app.stats.disks.is_empty() { return; }

    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(inner);

    // Wave Chart (Sparkline) for selected disk (if any) or first disk
    let selected_disk = app.stats.disks.get(app.selected_index).or_else(|| app.stats.disks.first());
    if let Some(disk) = selected_disk {
        let history = app.disk_latency_history.get(&disk.name);
        if let Some(data) = history {
            let data_floats: Vec<u64> = data.iter().map(|&v| (v * 10.0) as u64).collect(); // Scale for visibility
            
            // Color based on current latency
            let color = if disk.avg_latency_ms > 100.0 { Color::Red }
                        else if disk.avg_latency_ms > 20.0 { Color::Yellow }
                        else { Color::Green };

            let sparkline = Sparkline::default()
                .block(Block::default().title(format!(" 󰙄 Latency Wave: {} ({:.2} ms) ", disk.mount_point, disk.avg_latency_ms)))
                .data(&data_floats)
                .style(Style::default().fg(color));
            f.render_widget(sparkline, chunks[0]);
        }
    }

    // Latency Heatmap
    let heatmap_rect = chunks[1];
    let heatmap_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Length(1), Constraint::Min(0)])
        .split(heatmap_rect);

    f.render_widget(Paragraph::new("  Latency Heatmap Scale:"), heatmap_chunks[0]);
    
    // Legend
    let legend = Line::from(vec![
        Span::styled("  ■ <5ms (Healthy) ", Style::default().fg(Color::Green)),
        Span::styled(" ■ 20-100ms (Busy) ", Style::default().fg(Color::Yellow)),
        Span::styled(" ■ >100ms (Halt) ", Style::default().fg(Color::Red)),
    ]);
    f.render_widget(Paragraph::new(legend), heatmap_chunks[1]);

    // Health & TBW
    if let Some(disk) = selected_disk {
        let health_info = vec![
            Line::from(vec![
                Span::styled("  Health: ", Style::default().fg(COLOR_DIM)),
                Span::styled(format!("{} ", disk.health_pct.map(|h| format!("{:.0}%", h)).unwrap_or_else(|| "N/A".to_string())), 
                    Style::default().fg(if let Some(h) = disk.health_pct { if h < 10.0 { Color::Red } else { Color::Green } } else { COLOR_DIM }).add_modifier(Modifier::BOLD)),
                Span::styled("  Temp: ", Style::default().fg(COLOR_DIM)),
                Span::styled(format!("{} ", disk.temperature.map(|t| format!("{:.1}°C", t)).unwrap_or_else(|| "Unknown".to_string())),
                    Style::default().fg(if let Some(t) = disk.temperature { if t > 60.0 { Color::Red } else { Color::Green } } else { COLOR_DIM })),
                Span::styled("  TBW: ", Style::default().fg(COLOR_DIM)),
                Span::styled(disk.tbw_gb.map(|t| format!("{:.1} TB", t / 1024.0)).unwrap_or_else(|| "N/A".to_string()), Style::default().fg(Color::Rgb(180, 180, 100))),
            ])
        ];
        f.render_widget(Paragraph::new(health_info), heatmap_chunks[2]);
    }

    // Bottom Ribbon
    let ribbon_area = Rect::new(heatmap_rect.x + 2, heatmap_rect.y + heatmap_rect.height - 2, heatmap_rect.width.saturating_sub(4), 1);
    let mut spans = Vec::new();
    let ribbon_width = ribbon_area.width as usize;
    if ribbon_width > 0 {
        for (i, disk) in app.stats.disks.iter().enumerate() {
            let lat = disk.avg_latency_ms;
            let color = if lat > 100.0 { Color::Red }
                        else if lat > 20.0 { Color::Yellow }
                        else { Color::Green };
            
            let char_count = (ribbon_width / app.stats.disks.len()).max(1);
            let label = if ribbon_width / app.stats.disks.len() > 3 { format!(" {} ", disk.mount_point) } else { "█".repeat(char_count) };
            
            spans.push(Span::styled(label, Style::default().fg(Color::Black).bg(color).add_modifier(if i == app.selected_index { Modifier::BOLD | Modifier::UNDERLINED } else { Modifier::empty() })));
        }
    }
    f.render_widget(Paragraph::new(Line::from(spans)), ribbon_area);
}

fn draw_disk_list(f: &mut Frame, app: &mut App, area: Rect) {
    let mut rows = Vec::new();
    for (i, disk) in app.stats.disks.iter().enumerate() {
        let is_selected = i == app.selected_index;
        let style = if is_selected { Style::default().bg(Color::Rgb(50, 55, 75)) } else { Style::default() };
        let percent = if disk.total > 0 { (disk.used as f64 / disk.total as f64) * 100.0 } else { 0.0 };
        
        let usage_color = get_usage_gradient_color(percent as f32);
        let bar_spans = get_inline_gradient_spans(12, percent as f32);
        
        // Muted labels for type
        let type_color = if disk.kind.contains("SSD") { Color::Rgb(100, 200, 180) } else { COLOR_DIM };

        let latency_color = if disk.avg_latency_ms > 100.0 { Color::Red } else if disk.avg_latency_ms > 20.0 { Color::Yellow } else { Color::Green };
        let active_color = if disk.active_time_pct > 90.0 { Color::Red } else if disk.active_time_pct > 50.0 { Color::Yellow } else { Color::Green };
        let health_color = if let Some(h) = disk.health_pct { if h < 10.0 { Color::Red } else if h < 50.0 { Color::Yellow } else { Color::Green } } else { COLOR_DIM };

        rows.push(Row::new(vec![
            Cell::from(format!("󰋊 {}", disk.mount_point)).style(Style::default().fg(Color::White).add_modifier(if is_selected { Modifier::BOLD } else { Modifier::empty() })),
            Cell::from(disk.kind.clone()).style(Style::default().fg(type_color).add_modifier(Modifier::DIM)),
            Cell::from(format!("{:.1}", disk.avg_latency_ms)).style(Style::default().fg(latency_color)),
            Cell::from(format!("{:.0}%", disk.active_time_pct)).style(Style::default().fg(active_color)),
            Cell::from(disk.health_pct.map(|h| format!("{:.0}%", h)).unwrap_or_else(|| "N/A".to_string())).style(Style::default().fg(health_color)),
            Cell::from(format_bytes(disk.used)).style(Style::default().fg(Color::Rgb(180, 180, 100))), 
            Cell::from(format_bytes(disk.total)).style(Style::default().fg(COLOR_DIM).add_modifier(Modifier::DIM)),
            Cell::from(Line::from(bar_spans)),
            Cell::from(format!("{:.1}%", percent)).style(Style::default().fg(usage_color).add_modifier(Modifier::BOLD)),
        ]).style(style));
    }
    
    let table = Table::new(rows, [
        Constraint::Percentage(15), // Mount
        Constraint::Length(8),      // Type
        Constraint::Percentage(10), // Latency
        Constraint::Percentage(10), // Active
        Constraint::Percentage(10), // Health
        Constraint::Percentage(10), // Used
        Constraint::Percentage(10), // Total
        Constraint::Length(12),     // Bar
        Constraint::Percentage(5)   // %
    ])
    .header(Row::new(vec!["Mount", "Type", "Lat(ms)", "Act%", "Health", "Used", "Total", "Usage", "%"]).style(Style::default().fg(COLOR_DIM).add_modifier(Modifier::DIM | Modifier::UNDERLINED)))
    .block(Block::default().borders(Borders::NONE)); // Border handled by draw_gradient_border
    
    draw_gradient_border(f, area, "DISK LIST", COLOR_DIM);
    f.render_widget(table, Rect::new(area.x + 1, area.y + 1, area.width.saturating_sub(2), area.height.saturating_sub(2)));
}

fn draw_file_browser(f: &mut Frame, app: &mut App, area: Rect) {
    let current_path = app.disk_path_stack.last().map(|s| s.as_str()).unwrap_or("?");
    
    let title_str = format!(" 󰉋 {} ", current_path);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .title(make_gradient_line(&title_str, 200.0, 240.0)) // Cyan to Blue gradient title
        .border_style(Style::default().fg(COLOR_DIM));
    
    // Split area into Browser and Detail Pane
    let browser_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(0),
            Constraint::Length(8), // Fixed height for details
        ])
        .split(block.inner(area));

    f.render_widget(block, area);

    if app.is_scanning {
        let loading = Paragraph::new(" ⏳ Scanning directory... ")
            .style(Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD))
            .alignment(Alignment::Center);
        f.render_widget(loading, browser_chunks[0]);
        return;
    }
    
    let browser_inner = browser_chunks[0];
    let detail_inner = browser_chunks[1];

    let start_index = app.selected_index.saturating_sub(browser_inner.height as usize / 2);
    let mut rows = Vec::new();

    // Store selected entry for detail pane
    let mut selected_entry = None;

    for (i, entry) in app.disk_entries.iter().enumerate().skip(start_index).take(browser_inner.height as usize) {
        let is_selected = i == app.selected_index;
        if is_selected {
            selected_entry = Some(entry.clone());
        }
        
        let style = if is_selected { 
            Style::default().bg(Color::Rgb(50, 55, 75)) // Ultra-muted Slate bg
        } else if i % 2 == 0 {
            Style::default().bg(Color::Rgb(15, 15, 15))
        } else { 
            Style::default() 
        };

        let icon = if entry.is_dir { "" } else { "" };
        let icon_color = if entry.is_dir { COLOR_CPU } else { Color::White };
        
        let name_line = Line::from(vec![
            Span::styled(format!("{} ", icon), Style::default().fg(icon_color)),
            Span::styled(entry.name.clone(), if is_selected { 
                Style::default().fg(Color::White).add_modifier(Modifier::BOLD) 
            } else if entry.is_dir {
                Style::default().fg(icon_color).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::White)
            }),
        ]);
        
        // Show "..." if size is 0 and is_dir (calculating)
        let size_text = if entry.is_dir && entry.size == 0 {
             "...".to_string()
        } else {
             format_bytes(entry.size)
        };

        let type_text = if entry.is_dir {
            "Folder".to_string()
        } else {
            entry.extension.as_ref().map(|e| e.to_uppercase()).unwrap_or_else(|| "File".to_string())
        };

        let modified_text = entry.modified.map(|ts| {
            let dt: DateTime<Local> = DateTime::from_timestamp(ts as i64, 0)
                .map(|t| t.into())
                .unwrap_or_else(|| Local::now());
            dt.format("%Y-%m-%d %H:%M").to_string()
        }).unwrap_or_else(|| "---".to_string());

        rows.push(Row::new(vec![
            Cell::from(name_line),
            Cell::from(type_text).style(Style::default().fg(COLOR_DIM)),
            Cell::from(size_text).style(Style::default().fg(if entry.is_dir { COLOR_DIM } else { Color::Rgb(180, 180, 100) })),
            Cell::from(modified_text).style(Style::default().fg(COLOR_DIM).add_modifier(Modifier::DIM)),
        ]).style(style));
    }
    
    let table = Table::new(rows, [
        Constraint::Percentage(45), // Name
        Constraint::Length(10),     // Type
        Constraint::Length(12),     // Size
        Constraint::Length(17),     // Modified
    ])
    .header(Row::new(vec!["Name", "Type", "Size", "Modified"]).style(Style::default().fg(COLOR_DIM).add_modifier(Modifier::UNDERLINED)))
    .column_spacing(1);
        
    f.render_widget(table, browser_inner);

    // Render Detail Pane
    if let Some(entry) = selected_entry {
        let parent_disk_fs = app.disk_details_index
            .and_then(|idx| app.stats.disks.get(idx))
            .map(|d| d.file_system.as_str())
            .unwrap_or("Unknown");

        let detail_block = Block::default()
            .borders(Borders::TOP)
            .border_style(Style::default().fg(COLOR_DIM).add_modifier(Modifier::DIM))
            .title(Span::styled("  SELECTED ITEM DETAILS ", Style::default().fg(COLOR_CPU).add_modifier(Modifier::BOLD)));
        
        let sub_area = detail_block.inner(detail_inner);
        f.render_widget(detail_block, detail_inner);

        let modified_full = entry.modified.map(|ts| {
            let dt: DateTime<Local> = DateTime::from_timestamp(ts as i64, 0)
                .map(|t| t.into())
                .unwrap_or_else(|| Local::now());
            dt.format("%Y-%m-%d %H:%M:%S").to_string()
        }).unwrap_or_else(|| "Unknown".to_string());

        let full_path = format!("{}{}{}", current_path, if current_path.ends_with('\\') || current_path.ends_with('/') { "" } else { "\\" }, entry.name);

        let left_col = vec![
            Line::from(vec![Span::styled("  Name: ", Style::default().fg(COLOR_DIM)), Span::styled(&entry.name, Style::default().fg(Color::White).add_modifier(Modifier::BOLD))]),
            Line::from(vec![Span::styled("  Path: ", Style::default().fg(COLOR_DIM)), Span::styled(full_path, Style::default().fg(Color::White).add_modifier(Modifier::ITALIC))]),
            Line::from(vec![Span::styled("  Type: ", Style::default().fg(COLOR_DIM)), Span::styled(if entry.is_dir { "Directory Cluster" } else { "Binary/Text Data" }, Style::default().fg(COLOR_CPU))]),
        ];

        let right_col = vec![
            Line::from(vec![Span::styled("  Size: ", Style::default().fg(COLOR_DIM)), Span::styled(format!("{} ({} bytes)", format_bytes(entry.size), entry.size), Style::default().fg(Color::Rgb(180, 180, 100)))]),
            Line::from(vec![Span::styled("  Mod:  ", Style::default().fg(COLOR_DIM)), Span::styled(modified_full, Style::default().fg(COLOR_CYBER_MAGENTA))]),
            Line::from(vec![Span::styled("  FS:   ", Style::default().fg(COLOR_DIM)), Span::styled(parent_disk_fs, Style::default().fg(COLOR_CYBER_BLUE))]),
        ];

        let detail_chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(60), Constraint::Percentage(40)])
            .split(sub_area);

        f.render_widget(Paragraph::new(left_col), detail_chunks[0]);
        f.render_widget(Paragraph::new(right_col), detail_chunks[1]);
    }
}

fn draw_processes(f: &mut Frame, app: &mut App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(0), Constraint::Length(3)])
        .split(area);

    let header_cells = ["PID", "Name", "CPU%", "Mem", "Read/s", "Write/s"]
        .iter()
        .enumerate()
        .map(|(i, h)| {
            let col = match i {
                0 => SortColumn::Pid,
                1 => SortColumn::Name,
                2 => SortColumn::Cpu,
                3 => SortColumn::Mem,
                4 => SortColumn::DiskRead,
                5 => SortColumn::DiskWrite,
                _ => SortColumn::Cpu,
            };
            let style = if app.sort_col == col { 
                Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD) 
            } else { 
                Style::default().fg(COLOR_DIM)
            };
            let arrow = if app.sort_col == col {
                if app.sort_desc { " ▼" } else { " ▲" }
            } else { "" };
            Cell::from(format!("{}{}", h, arrow)).style(style)
        });
    let header = Row::new(header_cells).style(Style::default().add_modifier(Modifier::UNDERLINED));

    let block_area = chunks[0];
    draw_gradient_border(f, block_area, &format!("PROCESSES ({})", app.filtered_processes.len()), Color::Magenta);
    
    let inner = Rect::new(block_area.x + 1, block_area.y + 1, block_area.width.saturating_sub(2), block_area.height.saturating_sub(2));
    let start_index = app.selected_index.saturating_sub(inner.height as usize / 2);
    let view_rows = app.filtered_processes.iter().skip(start_index).take(inner.height as usize).enumerate().map(|(i, proc)| {
        let actual_index = start_index + i;
        let is_selected = actual_index == app.selected_index;
        let style = if is_selected {
            Style::default().bg(Color::Rgb(50, 55, 75)) // Ultra-muted Slate bg
        } else if actual_index % 2 == 0 {
            Style::default().bg(Color::Rgb(15, 15, 15)) // Subtle alternate
        } else {
            Style::default()
        };
        
        // Gradient for CPU
        let cpu_val = proc.2;
        let cpu_color = get_usage_gradient_color(cpu_val as f32);
        
        Row::new(vec![
            Cell::from(proc.0.to_string()).style(Style::default().fg(COLOR_DIM).add_modifier(Modifier::DIM)),
            Cell::from(proc.1.clone()).style(if is_selected { Style::default().fg(Color::White).add_modifier(Modifier::BOLD) } else { Style::default().fg(Color::White) }),
            Cell::from(format!("{:.1}%", cpu_val)).style(Style::default().fg(cpu_color).add_modifier(Modifier::BOLD)),
            Cell::from(format_bytes(proc.3)).style(Style::default().fg(Color::Rgb(100, 140, 180))), // Muted blue for mem
            Cell::from(format_bytes(proc.4)).style(Style::default().fg(COLOR_DIM)),
            Cell::from(format_bytes(proc.5)).style(Style::default().fg(COLOR_DIM)),
        ]).style(style)
    });

    let table = Table::new(view_rows, [
        Constraint::Length(8),
        Constraint::Percentage(30),
        Constraint::Length(8),
        Constraint::Length(10),
        Constraint::Length(10),
        Constraint::Length(10),
    ])
    .header(header)
    .column_spacing(1);
    
    f.render_widget(table, inner);

    // Search bar
    let search_style = if app.input_mode == InputMode::Editing {
        Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(COLOR_DIM)
    };
    
    let search_text = format!("  Search: {}{}", app.process_search, if app.input_mode == InputMode::Editing { "█" } else { "" });
    let search_bar = Paragraph::new(search_text)
        .block(Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(search_style)
            .title(" [F] Filter "));
    f.render_widget(search_bar, chunks[1]);
}

fn format_bytes(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;
    const TB: u64 = GB * 1024;

    if bytes >= TB {
        format!("{:.2} TB", bytes as f64 / TB as f64)
    } else if bytes >= GB {
        format!("{:.2} GB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.2} MB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.2} KB", bytes as f64 / KB as f64)
    } else {
        format!("{} B", bytes)
    }
}
fn draw_gpu_tab(f: &mut Frame, app: &mut App, area: Rect) {
    if app.stats.gpus.is_empty() {
        draw_gradient_border(f, area, " GPU MONITORING ", Color::Red);
        let msg = Paragraph::new("No GPUs detected or monitoring unavailable.").alignment(Alignment::Center);
        f.render_widget(msg, area);
        return;
    }

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(50), Constraint::Min(0)])
        .split(area);

    let gpu_count = app.stats.gpus.len();
    let gpu_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints(vec![Constraint::Percentage(100 / gpu_count as u16); gpu_count])
        .split(chunks[0]);

    for (i, gpu) in app.stats.gpus.iter().enumerate() {
        let area = gpu_chunks[i];
        draw_gradient_border(f, area, &format!(" GPU: {} ", gpu.name), Color::Magenta);
        let inner = Rect::new(area.x + 1, area.y + 1, area.width.saturating_sub(2), area.height.saturating_sub(2));
        
        let v_chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3), // VRAM
                Constraint::Length(3), // Load 3D
                Constraint::Length(3), // Load Video
                Constraint::Min(0),    // Sensors
            ])
            .split(inner);

        // VRAM
        let vram_pct = (gpu.memory.dedicated_usage as f32 / gpu.memory.dedicated_limit.max(1) as f32) * 100.0;
        draw_custom_gradient_gauge(f, v_chunks[0], "VRAM:", vram_pct, &format!("{:.1}G / {:.1}G ({:.1}%)", gpu.memory.dedicated_usage as f32 / 1_073_741_824.0, gpu.memory.dedicated_limit as f32 / 1_073_741_824.0, vram_pct));

        // Load 3D
        draw_custom_gradient_gauge(f, v_chunks[1], "3D Load:", gpu.engines.utilization_3d, &format!("{:.1}%", gpu.engines.utilization_3d));

        // Load Video
        draw_custom_gradient_gauge(f, v_chunks[2], "Video:", gpu.engines.utilization_video, &format!("{:.1}%", gpu.engines.utilization_video));

        // Sensors
        let mut sensors = Vec::new();
        if let Some(t) = gpu.temperature { sensors.push(format!("Temp: {:.1}C", t)); }
        if let Some(fan) = gpu.fan_speed { sensors.push(format!("Fan: {}%", fan)); }
        if let Some(p) = gpu.power_usage { sensors.push(format!("Power: {:.1}W", p)); }
        
        let sensor_line = Paragraph::new(sensors.join("  |  ")).style(Style::default().fg(Color::White));
        f.render_widget(sensor_line, v_chunks[3]);
    }
}

fn draw_power_tab(f: &mut Frame, app: &mut App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(40), Constraint::Min(0)])
        .split(area);

    draw_gradient_border(f, chunks[0], " BATTERY STATUS ", Color::Green);
    let inner_battery = Rect::new(chunks[0].x + 1, chunks[0].y + 1, chunks[0].width.saturating_sub(2), chunks[0].height.saturating_sub(2));
    
    if let Some(battery) = &app.stats.battery {
        let bat_chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
            .split(inner_battery);

        draw_custom_gradient_gauge(f, bat_chunks[0], "Charge:", battery.percentage, &format!("{:.1}% ({})", battery.percentage, battery.state));

        let details = vec![
            Line::from(vec![Span::raw("Health: "), Span::styled(format!("{:.1}%", battery.health.unwrap_or(0.0)), Style::default().fg(Color::Cyan))]),
            Line::from(vec![Span::raw("Power Draw: "), Span::styled(format!("{:.2} W", battery.energy_rate.unwrap_or(0.0)), Style::default().fg(Color::Yellow))]),
            Line::from(vec![Span::raw("Voltage: "), Span::raw(format!("{:.2} V", battery.voltage.unwrap_or(0.0)))]),
        ];
        Paragraph::new(details).render(bat_chunks[1], f.buffer_mut());
    } else {
        f.render_widget(Paragraph::new("No battery detected.").alignment(Alignment::Center), inner_battery);
    }

    draw_gradient_border(f, chunks[1], " POWER PLANS ", Color::Blue);
    let inner_plans = Rect::new(chunks[1].x + 1, chunks[1].y + 1, chunks[1].width.saturating_sub(2), chunks[1].height.saturating_sub(2));
    
    let rows: Vec<Row> = app.stats.power_plans.iter().enumerate().map(|(i, plan)| {
        let style = if plan.is_active { Style::default().fg(COLOR_CYBER_MAGENTA).add_modifier(Modifier::BOLD) } else { Style::default().fg(Color::White) };
        let prefix = if plan.is_active { "󰄬 " } else { "  " };
        let id_style = if i == app.selected_index && app.active_tab == Tab::Power { Style::default().bg(Color::Rgb(60, 60, 60)) } else { Style::default() };
        
        Row::new(vec![
            Cell::from(format!("{}{}", prefix, plan.name)).style(style),
            Cell::from(plan.guid.chars().take(8).collect::<String>() + "...").style(Style::default().fg(COLOR_DIM)),
        ]).style(id_style)
    }).collect();

    Table::new(rows, [Constraint::Percentage(60), Constraint::Percentage(40)])
        .header(Row::new(vec!["Plan Name", "GUID"]).style(Style::default().add_modifier(Modifier::UNDERLINED)))
        .render(inner_plans, f.buffer_mut());
}

fn draw_network_tab(f: &mut Frame, app: &mut App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(10), Constraint::Min(0)])
        .split(area);

    draw_gradient_border(f, chunks[0], " BANDWIDTH OVERVIEW ", COLOR_CYBER_ORANGE);
    let inner_charts = Rect::new(chunks[0].x + 1, chunks[0].y + 1, chunks[0].width.saturating_sub(2), chunks[0].height.saturating_sub(2));
    let chart_grid = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(inner_charts);

    draw_braille_chart(f, chart_grid[0], &app.net_rx_history, COLOR_CYBER_BLUE, 1024.0 * 1024.0);
    draw_braille_chart(f, chart_grid[1], &app.net_tx_history, COLOR_CYBER_MAGENTA, 1024.0 * 1024.0);

    let bottom_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(40), Constraint::Percentage(60)])
        .split(chunks[1]);

    draw_gradient_border(f, bottom_chunks[0], " PROCESS NETWORK ", COLOR_CYBER_BLUE);
    let inner_proc = Rect::new(bottom_chunks[0].x + 1, bottom_chunks[0].y + 1, bottom_chunks[0].width.saturating_sub(2), bottom_chunks[0].height.saturating_sub(2));
    
    let mut process_items: Vec<_> = app.stats.process_network.clone();
    process_items.sort_by(|a, b| (b.download_speed + b.upload_speed).partial_cmp(&(a.download_speed + a.upload_speed)).unwrap_or(std::cmp::Ordering::Equal));

    let rows: Vec<Row> = process_items.iter().take(20).map(|p| {
        Row::new(vec![
            Cell::from(format!("{}", p.pid)),
            Cell::from(format_speed(p.download_speed as f32)),
            Cell::from(format_speed(p.upload_speed as f32)),
            Cell::from(format!("{}", p.connection_count)),
        ]).style(Style::default().fg(Color::White))
    }).collect();

    let table = Table::new(rows, [Constraint::Percentage(25), Constraint::Percentage(25), Constraint::Percentage(25), Constraint::Percentage(25)])
        .header(Row::new(vec!["PID", "Down", "Up", "Conns"]).style(Style::default().add_modifier(Modifier::UNDERLINED)));
    f.render_widget(table, inner_proc);

    draw_gradient_border(f, bottom_chunks[1], " ACTIVE CONNECTIONS ", Color::Magenta);
    let inner_conn = Rect::new(bottom_chunks[1].x + 1, bottom_chunks[1].y + 1, bottom_chunks[1].width.saturating_sub(2), bottom_chunks[1].height.saturating_sub(2));

    let conn_rows: Vec<Row> = app.stats.network_connections.iter().take(40).map(|c| {
        Row::new(vec![
            Cell::from(c.protocol.clone()),
            Cell::from(format!("{}:{}", c.local_addr, c.local_port)),
            Cell::from(" -> "),
            Cell::from(format!("{}:{}", c.remote_addr, c.remote_port)),
            Cell::from(c.state.clone()),
        ]).style(Style::default().fg(Color::White))
    }).collect();

    let conn_table = Table::new(conn_rows, [Constraint::Length(4), Constraint::Percentage(35), Constraint::Length(4), Constraint::Percentage(35), Constraint::Min(10)]);
    f.render_widget(conn_table, inner_conn);
}

fn draw_services_tab(f: &mut Frame, app: &mut App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(0)])
        .split(area);

    // Search Bar
    let search_title = if app.input_mode == InputMode::Editing && app.active_tab == Tab::Services {
        format!(" SEARCH SERVICES (Active: {}) ", app.service_search)
    } else {
        " SEARCH SERVICES [/ to filter] ".to_string()
    };
    draw_gradient_border(f, chunks[0], &search_title, Color::Cyan);

    let main_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(70), Constraint::Percentage(30)])
        .split(chunks[1]);

    // Service Table
    draw_gradient_border(f, main_chunks[0], " WINDOWS SERVICES ", Color::Blue);
    let inner_table = Rect::new(main_chunks[0].x + 1, main_chunks[0].y + 1, main_chunks[0].width.saturating_sub(2), main_chunks[0].height.saturating_sub(2));

    let rows: Vec<Row> = app.filtered_services.iter().enumerate().map(|(i, s)| {
        let status_style = match s.status.as_str() {
            "Running" => Style::default().fg(Color::Green),
            "Stopped" => Style::default().fg(Color::Red),
            _ => Style::default().fg(Color::Yellow),
        };
        
        let row_style = if i == app.selected_index && app.active_tab == Tab::Services {
            Style::default().bg(Color::Rgb(50, 50, 70))
        } else {
            Style::default()
        };

        Row::new(vec![
            Cell::from(s.name.clone()),
            Cell::from(s.display_name.clone()),
            Cell::from(s.status.clone()).style(status_style),
        ]).style(row_style)
    }).collect();

    let table = Table::new(rows, [Constraint::Percentage(25), Constraint::Percentage(55), Constraint::Percentage(20)])
        .header(Row::new(vec!["Service", "Display Name", "Status"]).style(Style::default().add_modifier(Modifier::UNDERLINED)));
    f.render_widget(table, inner_table);

    // Detail Panel
    draw_gradient_border(f, main_chunks[1], " SERVICE DETAILS ", Color::Magenta);
    let inner_detail = Rect::new(main_chunks[1].x + 1, main_chunks[1].y + 1, main_chunks[1].width.saturating_sub(2), main_chunks[1].height.saturating_sub(2));

    if let Some(summary) = app.filtered_services.get(app.selected_index) {
        let service = if let Some(details) = &app.service_details {
            if details.name == summary.name { details } else { summary }
        } else {
            summary
        };
        let details = vec![
            Line::from(vec![Span::styled("Name: ", Style::default().fg(COLOR_DIM)), Span::raw(&service.name)]),
            Line::from(vec![Span::styled("State: ", Style::default().fg(COLOR_DIM)), Span::raw(&service.status)]),
            Line::from(vec![Span::styled("PID: ", Style::default().fg(COLOR_DIM)), Span::raw(service.pid.map(|p| p.to_string()).unwrap_or_else(|| "N/A".to_string()))]),
            Line::from(""),
            Line::from(vec![Span::styled("Path: ", Style::default().fg(COLOR_DIM))]),
            Line::from(Span::raw(service.binary_path.as_deref().unwrap_or("Unknown"))),
            Line::from(""),
            Line::from(vec![Span::styled("Dependencies: ", Style::default().fg(COLOR_DIM))]),
        ];
        // Shortened list
        let mut dep_text = Vec::new();
        for dep in service.dependencies.iter().take(5) {
            dep_text.push(Line::from(format!(" - {}", dep)));
        }
        if service.dependencies.is_empty() {
             dep_text.push(Line::from(" None"));
        }

        let mut final_lines = details;
        final_lines.extend(dep_text);
        Paragraph::new(final_lines).wrap(ratatui::widgets::Wrap { trim: true }).render(inner_detail, f.buffer_mut());
    }
}

fn draw_boot_tab(f: &mut Frame, app: &mut App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(12), Constraint::Min(0)])
        .split(area);

    draw_gradient_border(f, chunks[0], " STARTUP IMPACT ANALYSIS ", Color::Yellow);
    let inner_impact = Rect::new(chunks[0].x + 1, chunks[0].y + 1, chunks[0].width.saturating_sub(2), chunks[0].height.saturating_sub(2));

    let stats_text = vec![
        Line::from(vec![Span::raw("Total Items: "), Span::styled(app.startup_items.len().to_string(), Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD))]),
        Line::from(""),
        Line::from("The following items launch automatically when Windows starts."),
        Line::from("Reducing startup items can significantly improve boot time."),
    ];
    f.render_widget(Paragraph::new(stats_text), inner_impact);

    draw_gradient_border(f, chunks[1], " STARTUP ITEMS ", Color::Cyan);
    let inner_items = Rect::new(chunks[1].x + 1, chunks[1].y + 1, chunks[1].width.saturating_sub(2), chunks[1].height.saturating_sub(2));

    let rows: Vec<Row> = app.startup_items.iter().enumerate().map(|(i, item)| {
        let row_style = if i == app.selected_index && app.active_tab == Tab::Boot {
            Style::default().bg(Color::Rgb(50, 50, 70))
        } else {
            Style::default()
        };

        Row::new(vec![
            Cell::from(item.name.clone()),
            Cell::from(item.source.clone()).style(Style::default().fg(COLOR_DIM)),
            Cell::from(item.command.clone()).style(Style::default().fg(Color::DarkGray)),
            Cell::from("Medium").style(Style::default().fg(Color::Yellow)), // Placeholder impact
        ]).style(row_style)
    }).collect();

    let table = Table::new(rows, [Constraint::Percentage(20), Constraint::Percentage(20), Constraint::Percentage(50), Constraint::Percentage(10)])
        .header(Row::new(vec!["App Name", "Source", "Command", "Impact"]).style(Style::default().add_modifier(Modifier::UNDERLINED)));
    f.render_widget(table, inner_items);
}

fn format_speed(bytes_per_sec: f32) -> String {
    if bytes_per_sec > 1024.0 * 1024.0 {
        format!("{:.2} MB/s", bytes_per_sec / (1024.0 * 1024.0))
    } else if bytes_per_sec > 1024.0 {
        format!("{:.2} KB/s", bytes_per_sec / 1024.0)
    } else {
        format!("{:.2} B/s", bytes_per_sec)
    }
}
