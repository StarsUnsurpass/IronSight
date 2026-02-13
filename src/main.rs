mod app;
mod monitor;
mod ui;
mod gpu;
mod power;
mod network;
mod services;
mod startup;

use std::{
    error::Error,
    io,
    time::{Duration, Instant},
};
#[cfg(unix)]
use std::os::unix::process::CommandExt;

use crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{backend::CrosstermBackend, Terminal};
use crate::app::App;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Console::SetConsoleOutputCP;
        let _ = SetConsoleOutputCP(65001);
    }

    let mut app = App::new();

    // Setup terminal
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    // Run app
    let tick_rate = Duration::from_millis(16); // ~60 FPS
    let res = run_app(&mut terminal, &mut app, tick_rate);

    // Restore terminal
    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture
    )?;
    terminal.show_cursor()?;

    if let Err(err) = res {
        println!("{:?}", err)
    }

    Ok(())
}


// Removed ensure_root as mandatory elevation is no longer required.


// Administrative check is now handled via monitor/SensorReader if needed for UI reporting.

fn run_app<B: ratatui::backend::Backend>(
    terminal: &mut Terminal<B>,
    app: &mut App,
    tick_rate: Duration,
) -> io::Result<()> {
    let mut last_tick = Instant::now();
    loop {
        terminal.draw(|f| ui::draw::<B>(f, app))?;

        let timeout = tick_rate
            .checked_sub(last_tick.elapsed())
            .unwrap_or_else(|| Duration::from_secs(0));
        
        if event::poll(timeout)? {
            match event::read()? {
                Event::Key(key) => {
                    if key.kind == KeyEventKind::Press {
                        // Global keys
                        match key.code {
                            KeyCode::Char('q') if app.input_mode == crate::app::InputMode::Normal => return Ok(()),
                            KeyCode::Esc => app.back(),
                            KeyCode::Tab => app.next_tab(),
                            KeyCode::BackTab => app.prev_tab(),
                            _ => {}
                        }

                        if app.input_mode == crate::app::InputMode::Normal {
                            match key.code {
                                // Tab shortcuts
                                KeyCode::Char('d') => app.active_tab = crate::app::Tab::Dashboard,
                                KeyCode::Char('t') => app.active_tab = crate::app::Tab::Sensors,
                                KeyCode::Char('g') => app.active_tab = crate::app::Tab::Gpu,
                                KeyCode::Char('e') => app.active_tab = crate::app::Tab::Power,
                                KeyCode::Char('n') => app.active_tab = crate::app::Tab::Network,
                                // Handle 'h' for Back in Disks, otherwise Tab switch
                                KeyCode::Char('h') => {
                                    if app.active_tab == crate::app::Tab::Disks {
                                        app.back();
                                    } else {
                                        app.active_tab = crate::app::Tab::Disks;
                                    }
                                },
                                KeyCode::Char('p') => app.active_tab = crate::app::Tab::Processes,
                                KeyCode::Char('v') => app.active_tab = crate::app::Tab::Services,
                                KeyCode::Char('b') => app.active_tab = crate::app::Tab::Boot,
                                
                                // Vim Navigation & Selection
                                KeyCode::Char('j') | KeyCode::Down => app.move_selection(1),
                                KeyCode::Char('k') | KeyCode::Up => app.move_selection(-1),
                                KeyCode::Char('l') => app.select(),
                                KeyCode::Enter => app.select(),
                                
                                // Search
                                KeyCode::Char('/') => {
                                    app.input_mode = crate::app::InputMode::Editing;
                                },
                                
                                // Modal toggle
                                KeyCode::Char('m') => app.show_modal = !app.show_modal,
                                
                                _ => {}
                            }

                            // Specific actions
                            match app.active_tab {
                                crate::app::Tab::Processes => {
                                    if key.code == KeyCode::Char('k') { app.kill_selected_process(); }
                                    if key.code == KeyCode::F(1) { app.toggle_sort(crate::app::SortColumn::Pid); }
                                    if key.code == KeyCode::F(2) { app.toggle_sort(crate::app::SortColumn::Name); }
                                    if key.code == KeyCode::F(3) { app.toggle_sort(crate::app::SortColumn::Cpu); }
                                    if key.code == KeyCode::F(4) { app.toggle_sort(crate::app::SortColumn::Mem); }
                                },
                                crate::app::Tab::Services => {
                                    if key.code == KeyCode::Char('s') { app.control_service("start"); }
                                    if key.code == KeyCode::Char('t') { app.control_service("stop"); }
                                    if key.code == KeyCode::Char('r') { app.control_service("restart"); }
                                },
                                _ => {}
                            }
                        } else {
                            // Editing Mode (Search)
                            match key.code {
                                KeyCode::Esc | KeyCode::Enter => app.input_mode = crate::app::InputMode::Normal,
                                KeyCode::Backspace => {
                                    match app.active_tab {
                                        crate::app::Tab::Processes => {
                                            app.process_search.pop();
                                            app.update_filtered_processes();
                                        },
                                        crate::app::Tab::Services => {
                                            app.service_search.pop();
                                            app.update_filtered_services();
                                        },
                                        _ => {}
                                    }
                                },
                                KeyCode::Char(c) => {
                                    match app.active_tab {
                                        crate::app::Tab::Processes => {
                                            app.process_search.push(c);
                                            app.update_filtered_processes();
                                        },
                                        crate::app::Tab::Services => {
                                            app.service_search.push(c);
                                            app.update_filtered_services();
                                        },
                                        _ => {}
                                    }
                                },
                                _ => {}
                            }
                        }
                    }
                },
                Event::Mouse(mouse) => {
                    match mouse.kind {
                        crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left) => {
                            if mouse.row >= 1 && mouse.row <= 3 {
                                if mouse.column < 10 { app.active_tab = crate::app::Tab::Dashboard; }
                                else if mouse.column < 24 { app.active_tab = crate::app::Tab::Sensors; }
                                else if mouse.column < 33 { app.active_tab = crate::app::Tab::Gpu; }
                                else if mouse.column < 45 { app.active_tab = crate::app::Tab::Power; }
                                else if mouse.column < 55 { app.active_tab = crate::app::Tab::Network; }
                                else if mouse.column < 67 { app.active_tab = crate::app::Tab::Disks; }
                                else if mouse.column < 78 { app.active_tab = crate::app::Tab::Processes; }
                                else if mouse.column < 88 { app.active_tab = crate::app::Tab::Services; }
                                else { app.active_tab = crate::app::Tab::Boot; }
                                app.selected_index = 0;
                            }
                            if app.active_tab == crate::app::Tab::Dashboard && mouse.row > 4 && mouse.row < 15 {
                                app.show_modal = true;
                            }
                        },
                        crossterm::event::MouseEventKind::ScrollUp => app.move_selection(-1),
                        crossterm::event::MouseEventKind::ScrollDown => app.move_selection(1),
                        _ => {}
                    }
                },
                _ => {}
            }
        }
        
        if last_tick.elapsed() >= tick_rate {
            app.on_tick();
            last_tick = Instant::now();
        }
    }
}