use crate::monitor::{Monitor, SystemStats, FastStats, ExtendedSensorData, DiskInfo};
use std::collections::{VecDeque, HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Tab {
    Dashboard,
    Sensors,
    Gpu,
    Power,
    Network,
    Disks,
    Processes,
    Services,
    Boot,
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub enum InputMode {
    Normal,
    Editing,
}

#[derive(Copy, Clone, Debug, PartialEq)]
#[allow(dead_code)]
pub enum SortColumn {
    Pid,
    Name,
    Cpu,
    Mem,
    DiskRead,
    DiskWrite,
}

#[derive(Clone, Debug)]
pub struct FileEntry {
    pub name: String,
    pub size: u64,
    pub is_dir: bool,
    pub modified: Option<u64>, // Unix timestamp
    pub extension: Option<String>,
}

/// Messages sent from background workers to the UI thread.
pub enum WorkerMessage {
    FastStats(FastStats),
    SlowStats {
        disks: Vec<DiskInfo>,
        battery: Option<crate::power::BatteryData>,
        power_plans: Vec<crate::power::PowerPlan>,
        startup_items: Vec<crate::startup::StartupItem>,
        services: Vec<crate::services::ServiceInfo>,
    },
    HeavyStats {
        sensor_data: std::result::Result<ExtendedSensorData, String>,
        is_admin: bool,
        gpus: Vec<crate::gpu::GpuData>,
        total_rx: f64,
        total_tx: f64,
        proc_net: Vec<crate::network::ProcessNetworkStats>,
        net_conns: Vec<crate::network::ConnectionInfo>,
    },
    Processes(Vec<(i32, String, f64, u64, u64, u64)>),
}

pub struct App {
    pub stats: SystemStats,
    pub filtered_processes: Vec<(i32, String, f64, u64, u64, u64)>,
    pub process_search: String,
    pub sort_col: SortColumn,
    pub sort_desc: bool,
    pub input_mode: InputMode,
    
    pub cpu_history: Vec<VecDeque<f64>>,
    pub mem_history: VecDeque<f64>,
    pub net_rx_history: VecDeque<f64>,
    pub net_tx_history: VecDeque<f64>,
    pub last_net_rx: u64,
    pub last_net_tx: u64,
    pub history_len: usize,
    pub active_tab: Tab,
    pub selected_index: usize,
    
    // UI & Animation state
    pub tick_count: u64,
    pub show_modal: bool,
    
    // Disk Browser State
    pub disk_details_index: Option<usize>,
    pub disk_path_stack: Vec<String>,
    pub disk_entries: Vec<FileEntry>, 
    pub current_dir_total_size: u64,
    pub dir_size_cache: Arc<Mutex<HashMap<String, u64>>> ,
    pub active_calcs: Arc<Mutex<HashMap<String, Arc<std::sync::atomic::AtomicU64>>>>,
    pub pending_calcs: Arc<Mutex<HashSet<String>>> ,
    pub scan_rx: Option<Receiver<Vec<FileEntry>>>,
    pub is_scanning: bool,
    pub disk_latency_history: HashMap<String, VecDeque<f64>>,
    
    // Services & Startup
    pub filtered_services: Vec<crate::services::ServiceInfo>,
    pub service_search: String,
    pub service_details: Option<crate::services::ServiceInfo>,
    pub startup_items: Vec<crate::startup::StartupItem>,

    // Async Channel
    pub rx: Receiver<WorkerMessage>,
    pub monitor_static: crate::monitor::StaticData,
}

impl App {
    pub fn new() -> Self {
        let mut monitor = Monitor::new();
        let monitor_static = monitor.static_data.clone();
        
        // Setup channels
        let (tx, rx) = mpsc::channel();
        
        // Initial state
        let history_len = 200; // Increased for better Braille charts
        let cpu_history = (0..monitor_static.cpu_count)
            .map(|_| VecDeque::from(vec![0.0; history_len]))
            .collect();

        // Spawn Master Monitor Thread to handle different rates
        let tx_master = tx;
        std::thread::spawn(move || {
            let mut last_fast = Instant::now();
            let mut last_slow = Instant::now();
            let mut last_heavy = Instant::now();
            let mut last_proc = Instant::now();
            
            loop {
                let now = Instant::now();
                
                // Fast (500ms) - CPU, Mem, Net
                if now.duration_since(last_fast) >= Duration::from_millis(500) {
                    let fast = monitor.update_fast();
                    let _ = tx_master.send(WorkerMessage::FastStats(fast));
                    last_fast = now;
                }

                // Slow (5s) - Disks, Battery, Startup
                if now.duration_since(last_slow) >= Duration::from_secs(5) {
                    let stats = monitor.update(); // Full update for simple metrics
                    let _ = tx_master.send(WorkerMessage::SlowStats {
                        disks: stats.disks.clone(),
                        battery: stats.battery.clone(),
                        power_plans: stats.power_plans.clone(),
                        startup_items: stats.startup_items.clone(),
                        services: stats.services.clone(),
                    });
                    last_slow = now;
                }

                // Heavy (3s) - Sensors, GPU, Network Details
                if now.duration_since(last_heavy) >= Duration::from_secs(3) {
                    let stats = monitor.update();
                    let _ = tx_master.send(WorkerMessage::HeavyStats {
                        sensor_data: stats.sensor_data_result.clone(),
                        is_admin: stats.is_admin,
                        gpus: stats.gpus.clone(),
                        total_rx: stats.total_rx_speed,
                        total_tx: stats.total_tx_speed,
                        proc_net: stats.process_network.clone(),
                        net_conns: stats.network_connections.clone(),
                    });
                    last_heavy = now;
                }

                // Process (1s) - Polled
                if now.duration_since(last_proc) >= Duration::from_secs(1) {
                    let procs = monitor.update_processes();
                    let _ = tx_master.send(WorkerMessage::Processes(procs));
                    last_proc = now;
                }

                std::thread::sleep(Duration::from_millis(100)); // Sleep resolution
            }
        });

        let mut app = Self {
            stats: SystemStats::default(),
            filtered_processes: Vec::new(),
            process_search: String::new(),
            sort_col: SortColumn::Cpu,
            sort_desc: true,
            input_mode: InputMode::Normal,
            cpu_history,
            mem_history: VecDeque::from(vec![0.0; history_len]),
            net_rx_history: VecDeque::from(vec![0.0; history_len]),
            net_tx_history: VecDeque::from(vec![0.0; history_len]),
            last_net_rx: 0,
            last_net_tx: 0,
            history_len,
            active_tab: Tab::Dashboard,
            selected_index: 0,
            tick_count: 0,
            show_modal: false,
            disk_details_index: None,
            disk_path_stack: Vec::new(),
            disk_entries: Vec::new(),
            current_dir_total_size: 0,
            dir_size_cache: Arc::new(Mutex::new(HashMap::new())),
            active_calcs: Arc::new(Mutex::new(HashMap::new())),
            pending_calcs: Arc::new(Mutex::new(HashSet::new())),
            scan_rx: None,
            is_scanning: false,
            disk_latency_history: HashMap::new(),
            filtered_services: Vec::new(),
            service_search: String::new(),
            service_details: Option::None,
            startup_items: Vec::new(),
            rx,
            monitor_static: monitor_static.clone(),
        };
        
        app.stats.cpu_brand = monitor_static.cpu_brand;
        app.stats.mem_total = monitor_static.mem_total;
        app
    }

    pub fn on_tick(&mut self) {
        self.tick_count += 1;

        // Consume all pending messages
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                WorkerMessage::FastStats(fast) => {
                    self.stats.cpu_usage = fast.cpu_usage;
                    self.stats.mem_used = fast.mem_used;
                    self.stats.mem_available = fast.mem_available;
                    self.stats.swap_used = fast.swap_used;
                    self.stats.uptime = fast.uptime;
                    self.stats.load_avg = fast.load_avg;
                    self.stats.networks = fast.networks;

                    // Update History
                    for (i, usage) in self.stats.cpu_usage.iter().enumerate() {
                        if i < self.cpu_history.len() {
                            self.cpu_history[i].push_back(*usage as f64);
                            if self.cpu_history[i].len() > self.history_len { self.cpu_history[i].pop_front(); }
                        }
                    }
                    let mem_pct = (self.stats.mem_used as f64 / self.stats.mem_total.max(1) as f64) * 100.0;
                    self.mem_history.push_back(mem_pct);
                    if self.mem_history.len() > self.history_len { self.mem_history.pop_front(); }

                    let total_rx: u64 = self.stats.networks.iter().map(|(_, rx, _)| rx).sum();
                    let total_tx: u64 = self.stats.networks.iter().map(|(_, _, tx)| tx).sum();
                    if self.last_net_rx > 0 {
                        self.net_rx_history.push_back(total_rx.saturating_sub(self.last_net_rx) as f64);
                        self.net_tx_history.push_back(total_tx.saturating_sub(self.last_net_tx) as f64);
                        if self.net_rx_history.len() > self.history_len {
                            self.net_rx_history.pop_front();
                            self.net_tx_history.pop_front();
                        }
                    }
                    self.last_net_rx = total_rx;
                    self.last_net_tx = total_tx;
                }
                WorkerMessage::SlowStats { disks, battery, power_plans, startup_items, services } => {
                    self.stats.disks = disks;
                    self.stats.battery = battery;
                    self.stats.power_plans = power_plans;
                    self.startup_items = startup_items;
                    self.stats.services = services;
                    
                    for disk in &self.stats.disks {
                        let history = self.disk_latency_history.entry(disk.name.clone()).or_insert_with(|| VecDeque::from(vec![0.0; self.history_len]));
                        history.push_back(disk.avg_latency_ms);
                        if history.len() > self.history_len { history.pop_front(); }
                    }
                }
                WorkerMessage::HeavyStats { sensor_data, is_admin, gpus, total_rx, total_tx, proc_net, net_conns } => {
                    self.stats.sensor_data_result = sensor_data;
                    self.stats.is_admin = is_admin;
                    self.stats.gpus = gpus;
                    self.stats.total_rx_speed = total_rx;
                    self.stats.total_tx_speed = total_tx;
                    self.stats.process_network = proc_net;
                    self.stats.network_connections = net_conns;
                }
                WorkerMessage::Processes(procs) => {
                    self.stats.processes = procs;
                    self.update_filtered_processes();
                }
            }
        }

        // Poll for async scan results
        if let Some(rx) = &self.scan_rx {
             if let Ok(entries) = rx.try_recv() {
                 self.disk_entries = entries;
                 self.is_scanning = false;
                 let mut to_calc = Vec::new();
                 if let Some(parent) = self.disk_path_stack.last() {
                     let parent_path = std::path::Path::new(parent);
                     let cache = self.dir_size_cache.lock().unwrap();
                     let active = self.active_calcs.lock().unwrap();
                     for entry in &self.disk_entries {
                         if entry.is_dir {
                             let p_str = parent_path.join(&entry.name).to_string_lossy().to_string();
                             if !cache.contains_key(&p_str) && !active.contains_key(&p_str) { to_calc.push(p_str); }
                         }
                     }
                 }
                 self.current_dir_total_size = self.disk_entries.iter().map(|e| e.size).sum();
                 self.trigger_size_calcs_batch(to_calc);
                 self.scan_rx = None;
             }
        }
        
        if self.active_tab == Tab::Disks && self.disk_details_index.is_some() && !self.is_scanning {
            self.update_disk_entry_sizes();
        }
        self.update_filtered_services();
    }

    pub fn next_tab(&mut self) {
        self.active_tab = match self.active_tab {
            Tab::Dashboard => Tab::Sensors,
            Tab::Sensors => Tab::Gpu,
            Tab::Gpu => Tab::Power,
            Tab::Power => Tab::Network,
            Tab::Network => Tab::Disks,
            Tab::Disks => Tab::Processes,
            Tab::Processes => Tab::Services,
            Tab::Services => Tab::Boot,
            Tab::Boot => Tab::Dashboard,
        };
        self.selected_index = 0;
        self.input_mode = InputMode::Normal;
    }

    pub fn prev_tab(&mut self) {
        self.active_tab = match self.active_tab {
            Tab::Dashboard => Tab::Boot,
            Tab::Sensors => Tab::Dashboard,
            Tab::Gpu => Tab::Sensors,
            Tab::Power => Tab::Gpu,
            Tab::Network => Tab::Power,
            Tab::Disks => Tab::Network,
            Tab::Processes => Tab::Disks,
            Tab::Services => Tab::Processes,
            Tab::Boot => Tab::Services,
        };
        self.selected_index = 0;
        self.input_mode = InputMode::Normal;
    }

    pub fn move_selection(&mut self, delta: i32) {
        match self.active_tab {
            Tab::Disks => {
                let len = if self.disk_details_index.is_some() { self.disk_entries.len() } else { self.stats.disks.len() };
                if len > 0 {
                    let new_idx = self.selected_index as i32 + delta;
                    self.selected_index = new_idx.clamp(0, (len as i32).saturating_sub(1)) as usize;
                }
            }
            Tab::Processes => {
                let len = self.filtered_processes.len();
                if len > 0 {
                    let new_idx = self.selected_index as i32 + delta;
                    self.selected_index = new_idx.clamp(0, (len as i32).saturating_sub(1)) as usize;
                }
            }
            Tab::Sensors => {
                 if let Ok(data) = &self.stats.sensor_data_result {
                     let len = data.temperatures.len();
                     if len > 0 {
                         let new_idx = self.selected_index as i32 + delta;
                         self.selected_index = new_idx.clamp(0, (len as i32).saturating_sub(1)) as usize;
                     }
                 }
            }
            Tab::Power => {
                let len = self.stats.power_plans.len();
                if len > 0 {
                    let new_idx = self.selected_index as i32 + delta;
                    self.selected_index = new_idx.clamp(0, (len as i32).saturating_sub(1)) as usize;
                }
            }
            Tab::Services => {
                let len = self.filtered_services.len();
                if len > 0 {
                    let new_idx = self.selected_index as i32 + delta;
                    self.selected_index = new_idx.clamp(0, (len as i32).saturating_sub(1)) as usize;
                }
            }
            Tab::Boot => {
                let len = self.startup_items.len();
                if len > 0 {
                    let new_idx = self.selected_index as i32 + delta;
                    self.selected_index = new_idx.clamp(0, (len as i32).saturating_sub(1)) as usize;
                }
            }
            _ => {}
        }
    }

    pub fn select(&mut self) {
        if self.active_tab == Tab::Disks {
            if self.disk_details_index.is_some() {
                if let Some(entry) = self.disk_entries.get(self.selected_index).cloned() {
                    if entry.is_dir {
                        let mut new_path = self.disk_path_stack.last().cloned().unwrap_or_default();
                        if !new_path.ends_with('/') && !new_path.ends_with('\\') { new_path.push(std::path::MAIN_SEPARATOR); }
                        new_path.push_str(&entry.name);
                        self.disk_path_stack.push(new_path);
                        self.scan_current_dir();
                        self.selected_index = 0;
                    }
                }
            } else if let Some(disk) = self.stats.disks.get(self.selected_index).cloned() {
                self.disk_details_index = Some(self.selected_index);
                self.disk_path_stack = vec![disk.mount_point];
                self.scan_current_dir();
                self.selected_index = 0;
            }
        } else if self.active_tab == Tab::Power {
            if let Some(plan) = self.stats.power_plans.get(self.selected_index).cloned() {
                let collector = crate::power::PowerCollector::new();
                std::thread::spawn(move || { let _ = collector.set_power_plan(&plan.guid); });
            }
        }
    }

    pub fn back(&mut self) {
        if self.show_modal { self.show_modal = false; return; }
        if self.active_tab == Tab::Disks {
            if self.disk_path_stack.len() > 1 {
                self.disk_path_stack.pop();
                self.scan_current_dir();
                self.selected_index = 0;
            } else {
                self.disk_details_index = None;
                self.disk_path_stack.clear();
                self.disk_entries.clear();
                self.selected_index = 0;
            }
        } else if self.active_tab == Tab::Processes && self.input_mode == InputMode::Editing {
            self.input_mode = InputMode::Normal;
        }
    }

    pub fn update_filtered_processes(&mut self) {
        let search = self.process_search.to_lowercase();
        self.filtered_processes = self.stats.processes.iter()
            .filter(|(_, name, _, _, _, _)| search.is_empty() || name.to_lowercase().contains(&search))
            .cloned().collect();
            
        self.filtered_processes.sort_by(|a, b| {
            let cmp = match self.sort_col {
                SortColumn::Pid => a.0.cmp(&b.0),
                SortColumn::Name => a.1.cmp(&b.1),
                SortColumn::Cpu => a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal),
                SortColumn::Mem => a.3.cmp(&b.3),
                SortColumn::DiskRead => a.4.cmp(&b.4),
                SortColumn::DiskWrite => a.5.cmp(&b.5),
            };
            if self.sort_desc { cmp.reverse() } else { cmp }
        });
        if !self.filtered_processes.is_empty() && self.selected_index >= self.filtered_processes.len() { self.selected_index = self.filtered_processes.len() - 1; }
    }

    pub fn toggle_sort(&mut self, col: SortColumn) {
        if self.sort_col == col { self.sort_desc = !self.sort_desc; } else { self.sort_col = col; self.sort_desc = true; }
        self.update_filtered_processes();
    }

    pub fn update_filtered_services(&mut self) {
        if self.active_tab != Tab::Services { return; }
        let search = self.service_search.to_lowercase();
        self.filtered_services = self.stats.services.iter()
            .filter(|s| s.name.to_lowercase().contains(&search) || s.display_name.to_lowercase().contains(&search))
            .cloned().collect();
    }

    pub fn control_service(&mut self, action: &str) {
        if let Some(service) = self.filtered_services.get(self.selected_index) {
            let name = service.name.clone();
            let action = action.to_string();
            std::thread::spawn(move || { let _ = crate::services::ServiceCollector::new().control_service(&name, &action); });
        }
    }

    fn scan_current_dir(&mut self) {
        if let Some(path_str) = self.disk_path_stack.last().cloned() {
            self.is_scanning = true;
            let (tx, rx) = mpsc::channel();
            self.scan_rx = Some(rx);
            let cache = self.dir_size_cache.clone();
            let active = self.active_calcs.clone();
            std::thread::spawn(move || {
                let mut entries = Vec::new();
                if let Ok(read_dir) = std::fs::read_dir(&path_str) {
                    let cache = cache.lock().unwrap();
                    let active = active.lock().unwrap();
                    for entry in read_dir.flatten() {
                        let full_path = entry.path();
                        let is_dir = entry.metadata().map(|m| m.is_dir()).unwrap_or(false);
                        let size = if is_dir {
                            let p_str = full_path.to_string_lossy().to_string();
                            cache.get(&p_str).cloned().or_else(|| active.get(&p_str).map(|a| a.load(std::sync::atomic::Ordering::Relaxed))).unwrap_or(0)
                        } else { entry.metadata().map(|m| m.len()).unwrap_or(0) };
                        entries.push(FileEntry {
                            name: entry.file_name().to_string_lossy().to_string(),
                            size,
                            is_dir,
                            modified: entry.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()),
                            extension: if is_dir { None } else { full_path.extension().map(|e| e.to_string_lossy().to_string()) },
                        });
                    }
                }
                entries.sort_by(|a, b| if a.is_dir == b.is_dir { a.name.to_lowercase().cmp(&b.name.to_lowercase()) } else { b.is_dir.cmp(&a.is_dir) });
                let _ = tx.send(entries);
            });
        }
    }

    fn update_disk_entry_sizes(&mut self) {
        if let Some(parent_path) = self.disk_path_stack.last() {
            let mut changed = false;
            let cache = self.dir_size_cache.lock().unwrap();
            let active = self.active_calcs.lock().unwrap();
            let parent = std::path::Path::new(parent_path);
            for entry in &mut self.disk_entries {
                if entry.is_dir {
                    let p_str = parent.join(&entry.name).to_string_lossy().to_string();
                    let new_size = cache.get(&p_str).cloned().or_else(|| active.get(&p_str).map(|a| a.load(std::sync::atomic::Ordering::Relaxed))).unwrap_or(entry.size);
                    if entry.size != new_size { entry.size = new_size; changed = true; }
                }
            }
            if changed {
                self.disk_entries.sort_by(|a, b| if a.is_dir != b.is_dir { b.is_dir.cmp(&a.is_dir) } else { b.size.cmp(&a.size) });
                self.current_dir_total_size = self.disk_entries.iter().map(|e| e.size).sum();
            }
        }
    }

    fn trigger_size_calcs_batch(&self, paths: Vec<String>) {
        if paths.is_empty() { return; }
        let mut pending = self.pending_calcs.lock().unwrap();
        let mut active = self.active_calcs.lock().unwrap();
        let mut to_spawn = Vec::new();
        for path in paths.into_iter().take(50) {
            if pending.contains(&path) || active.contains_key(&path) { continue; }
            pending.insert(path.clone());
            let atomic = Arc::new(std::sync::atomic::AtomicU64::new(0));
            active.insert(path.clone(), atomic.clone());
            to_spawn.push((path, atomic));
        }
        drop(pending); drop(active);
        let cache = self.dir_size_cache.clone();
        let pending = self.pending_calcs.clone();
        let active = self.active_calcs.clone();
        for (path, atomic) in to_spawn {
            let c_cache = cache.clone(); let c_pending = pending.clone(); let c_active = active.clone();
            std::thread::spawn(move || {
                get_dir_size_live_serial(std::path::Path::new(&path), &atomic);
                let final_size = atomic.load(std::sync::atomic::Ordering::Relaxed);
                c_cache.lock().unwrap().insert(path.clone(), final_size);
                c_active.lock().unwrap().remove(&path);
                c_pending.lock().unwrap().remove(&path);
            });
        }
    }

    pub fn kill_selected_process(&mut self) {
        if let Some(proc) = self.filtered_processes.get(self.selected_index) {
             #[cfg(windows)] { let _ = std::process::Command::new("taskkill").arg("/F").arg("/PID").arg(proc.0.to_string()).spawn(); }
        }
    }
}

fn get_dir_size_live_serial(path: &std::path::Path, counter: &std::sync::atomic::AtomicU64) {
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() { get_dir_size_live_serial(&p, counter); }
            else if let Ok(meta) = entry.metadata() { counter.fetch_add(meta.len(), std::sync::atomic::Ordering::Relaxed); }
        }
    }
}
