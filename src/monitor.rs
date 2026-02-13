use sysinfo::{System, Disks, Networks, Components};
use std::collections::HashMap;

#[cfg(windows)]
use std::sync::{Arc, Mutex};
#[cfg(windows)]
use std::thread;
#[cfg(windows)]
use std::time::{Duration, Instant};
#[cfg(windows)]
use wmi::{WMIConnection, COMLibrary, Variant};
#[cfg(windows)]
use windows::{
    core::*,
    Win32::Foundation::*,
    Win32::System::Performance::*,
};

#[allow(dead_code)]
#[derive(Default, Clone, Debug)]
pub struct ExtendedSensorData {
    pub temperatures: HashMap<String, f32>,
    pub fans: HashMap<String, u32>,
    pub voltages: HashMap<String, f32>,
    pub powers: HashMap<String, f32>,
    pub clocks: HashMap<String, u32>,
    pub loads: HashMap<String, f32>,
}

use crate::gpu::{GpuCollector, GpuData};
use crate::power::{PowerCollector, BatteryData, PowerPlan};
use crate::services::ServiceInfo;
use crate::startup::StartupItem;

/// Static system data cached once at startup — never re-queried.
#[derive(Clone, Debug)]
pub struct StaticData {
    pub cpu_brand: String,
    pub cpu_count: usize,
    pub mem_total: u64,
    #[allow(dead_code)]
    pub swap_total: u64,
    pub hostname: String,
    #[allow(dead_code)]
    pub os_name: String,
}

/// Lightweight stats for fast (500ms) polling — CPU, memory, network.
#[derive(Clone, Debug)]
pub struct FastStats {
    pub cpu_usage: Vec<f32>,
    pub mem_used: u64,
    pub mem_available: u64,
    pub swap_used: u64,
    pub uptime: u64,
    pub load_avg: (f64, f64, f64),
    pub networks: Vec<(String, u64, u64)>,
}

#[derive(Clone, Debug, Default)]
pub struct DiskInfo {
    pub name: String,
    pub mount_point: String,
    pub total: u64,
    pub used: u64,
    pub file_system: String,
    pub kind: String,
    #[allow(dead_code)]
    pub is_removable: bool,
    // Advanced metrics
    pub avg_latency_ms: f64,
    pub active_time_pct: f32,
    #[allow(dead_code)]
    pub queue_depth: u32,
    pub health_pct: Option<f32>,
    pub tbw_gb: Option<f64>,
    pub temperature: Option<f32>,
}

#[derive(Debug, Clone)]
pub struct SystemStats {
    pub cpu_usage: Vec<f32>,
    pub cpu_brand: String,
    pub mem_total: u64,
    pub mem_used: u64,
    #[allow(dead_code)]
    pub mem_available: u64,
    pub swap_total: u64,
    pub swap_used: u64,
    pub uptime: u64,
    pub load_avg: (f64, f64, f64),
    pub disks: Vec<DiskInfo>, 
    pub networks: Vec<(String, u64, u64)>, // Name, Rx, Tx
    pub sensor_data_result: std::result::Result<ExtendedSensorData, String>,
    pub processes: Vec<(i32, String, f64, u64, u64, u64)>, // PID, Name, CPU, Mem, DiskRead, DiskWrite
    pub gpus: Vec<GpuData>,
    pub battery: Option<BatteryData>,
    pub power_plans: Vec<PowerPlan>,
    pub total_rx_speed: f64,
    pub total_tx_speed: f64,
    pub process_network: Vec<crate::network::ProcessNetworkStats>,
    pub network_connections: Vec<crate::network::ConnectionInfo>,
    pub is_admin: bool,
    pub services: Vec<ServiceInfo>,
    pub startup_items: Vec<StartupItem>,
}

impl Default for SystemStats {
    fn default() -> Self {
        Self {
            cpu_usage: Vec::new(),
            cpu_brand: String::new(),
            mem_total: 0,
            mem_used: 0,
            mem_available: 0,
            swap_total: 0,
            swap_used: 0,
            uptime: 0,
            load_avg: (0.0, 0.0, 0.0),
            disks: Vec::new(),
            networks: Vec::new(),
            sensor_data_result: Err("Initializing...".to_string()),
            processes: Vec::new(),
            gpus: Vec::new(),
            battery: None,
            power_plans: Vec::new(),
            total_rx_speed: 0.0,
            total_tx_speed: 0.0,
            process_network: Vec::new(),
            network_connections: Vec::new(),
            is_admin: false,
            services: Vec::new(),
            startup_items: Vec::new(),
        }
    }
}

pub struct Monitor {
    sys: System,
    disks: Disks,
    networks: Networks,
    components: Components,
    pub gpu_collector: GpuCollector,
    #[allow(dead_code)]
    pub power_collector: PowerCollector,
    #[allow(dead_code)]
    pub network_collector: crate::network::NetworkCollector,
    pub power_data: Arc<Mutex<(Option<BatteryData>, Vec<PowerPlan>)>>,
    pub network_data: Arc<Mutex<(f64, f64, Vec<crate::network::ProcessNetworkStats>, Vec<crate::network::ConnectionInfo>)>>,
    #[cfg(windows)]
    wmi_sensor_data: Arc<Mutex<(std::result::Result<ExtendedSensorData, String>, bool)>>,
    #[cfg(windows)]
    pub disk_data: Arc<Mutex<HashMap<String, (f64, f32, u32, Option<f32>, Option<f64>, Option<f32>)>>>,
    pub service_data: Arc<Mutex<Vec<ServiceInfo>>>,
    pub startup_data: Arc<Mutex<Vec<StartupItem>>>,
    /// Cached static data — queried once at startup.
    pub static_data: StaticData,
}

#[cfg(windows)]
fn get_lhm_direct_sensor_data() -> (std::result::Result<ExtendedSensorData, String>, bool) {
    use serde::Deserialize;
    
    #[derive(Deserialize, Debug)]
    struct LhmSensor {
        #[serde(rename = "Id")]
        id: String,
        #[serde(rename = "Name")]
        name: String,
        #[serde(rename = "Value")]
        value: f32,
        #[serde(rename = "Type")]
        sensor_type: String,
    }

    #[derive(Deserialize, Debug)]
    struct LhmOutput {
        #[serde(rename = "IsAdmin")]
        is_admin: Option<bool>,
        sensors: Option<Vec<LhmSensor>>,
        error: Option<String>,
    }
    
    // Get executable directory
    let exe_path = std::env::current_exe().ok();
    let exe_dir = exe_path.as_ref().and_then(|p| p.parent());
    
    // Try multiple locations for SensorReader.exe
    let possible_paths = vec![
        exe_dir.map(|p| p.join("scripts").join("SensorReader.exe")),
        exe_dir.map(|p| p.join("SensorReader.exe")),
        Some(std::path::PathBuf::from("scripts/SensorReader.exe")),
        Some(std::path::PathBuf::from("./scripts/SensorReader.exe")),
    ];
    
    let sensor_exe = possible_paths.into_iter()
        .flatten()
        .find(|p| p.exists());
    
    if sensor_exe.is_none() {
        return (std::result::Result::Err("SensorReader.exe not found".to_string()), false);
    }
    
    let exe = sensor_exe.unwrap();
    
    // Create new windowless command
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    let output = std::process::Command::new(&exe)
        .current_dir(exe.parent().unwrap_or(std::path::Path::new(".")))
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    
    match output {
        Ok(out) => {
            if out.status.success() {
                let stdout = String::from_utf8_lossy(&out.stdout);
                match serde_json::from_str::<LhmOutput>(&stdout) {
                    Ok(lhm_output) => {
                        let is_admin = lhm_output.is_admin.unwrap_or(false);
                        if let Some(err) = lhm_output.error {
                            return (std::result::Result::Err(err), is_admin);
                        }
                        
                        let mut data = ExtendedSensorData::default();
                        
                        if let Some(sensors) = lhm_output.sensors {
                            for s in sensors {
                                let friendly_name = parse_lhm_sensor_name(&s.id, &s.name);
                                match s.sensor_type.as_str() {
                                    "Temperature" => { data.temperatures.insert(friendly_name, s.value); },
                                    "Fan" => { data.fans.insert(friendly_name, s.value as u32); },
                                    "Control" => { data.fans.insert(format!("{} (%)", friendly_name), s.value as u32); },
                                    "Voltage" => { data.voltages.insert(friendly_name, s.value); },
                                    "Power" => { data.powers.insert(friendly_name, s.value); },
                                    "Clock" => { data.clocks.insert(friendly_name, s.value as u32); },
                                    "Load" => { data.loads.insert(friendly_name, s.value); },
                                    _ => {}
                                }
                            }
                        }
                        (std::result::Result::Ok(data), is_admin)
                    }
                    Err(e) => (std::result::Result::Err(format!("JSON parse error: {}", e)), false),
                }
            } else {
                let stderr = String::from_utf8_lossy(&out.stderr);
                (std::result::Result::Err(format!("SensorReader error: {}", stderr)), false)
            }
        }
        Err(e) => (std::result::Result::Err(format!("Failed to run SensorReader: {}", e)), false),
    }
}
// ... (skip parsers)

// Update impl Monitor
impl Monitor {
    pub fn new() -> Self {
        let mut sys = System::new_all();
        sys.refresh_all();
        let disks = Disks::new_with_refreshed_list();
        let networks = Networks::new_with_refreshed_list();
        let components = Components::new_with_refreshed_list();

        let gpu_collector = GpuCollector::new();
        let power_collector = PowerCollector::new();
        let background_power_collector = PowerCollector::new();
        let network_collector = crate::network::NetworkCollector::new();
        let power_data = Arc::new(Mutex::new((None, Vec::new())));
        let power_data_clone = power_data.clone();
        let network_data = Arc::new(Mutex::new((0.0, 0.0, Vec::new(), Vec::new())));
        let network_data_clone = network_data.clone();
        let disk_data = Arc::new(Mutex::new(HashMap::new()));
        let disk_data_clone = disk_data.clone();
        let service_data = Arc::new(Mutex::new(Vec::new()));
        let service_data_clone = service_data.clone();
        let startup_data = Arc::new(Mutex::new(Vec::new()));
        let startup_data_clone = startup_data.clone();

        #[cfg(windows)]
        {
            let wmi_sensor_data = Arc::new(Mutex::new((Ok(ExtendedSensorData::default()), false))); // (Result, IsAdmin)
            let wmi_sensor_data_clone = wmi_sensor_data.clone();
            
            // Background thread for heavy tasks
            let mut background_power_collector_thread = background_power_collector.clone();
            let mut network_collector_thread = network_collector.clone(); 
            let mut disk_collector = DiskCollector::new();
            let service_collector = crate::services::ServiceCollector::new();
            let startup_manager = crate::startup::StartupManager::new();

            thread::spawn(move || {
                let mut last_power_tick = Instant::now();
                let battery_manager = battery::Manager::new().ok();
                let mut dns_tick = 0;
                let mut last_disk_tick = Instant::now();
                let mut last_geek_tick = Instant::now();

                // Get WMI connection for SMART (reusable in thread)
                let com_lib = COMLibrary::new().ok();
                let wmi_conn = com_lib.as_ref().map(|com| WMIConnection::new(com.clone()).ok()).flatten();

                // Initial fetch
                if let Ok(services) = service_collector.get_services() {
                    if let Ok(mut lock) = service_data_clone.lock() {
                        *lock = services;
                    }
                }
                let startups = startup_manager.get_startup_items();
                if let Ok(mut lock) = startup_data_clone.lock() {
                    *lock = startups;
                }

                loop {
                    // Update sensors (every tick)
                    let (mut sensor_result, mut is_admin) = get_lhm_direct_sensor_data();
                    let (lenovo_result, lenovo_is_admin) = get_lenovo_sensor_data();
                    if lenovo_is_admin { is_admin = true; }

                    if let Ok(lenovo_data) = lenovo_result {
                        if let Ok(ref mut main_data) = sensor_result {
                            main_data.temperatures.extend(lenovo_data.temperatures);
                            main_data.fans.extend(lenovo_data.fans);
                        } else if sensor_result.is_err() {
                            sensor_result = Ok(lenovo_data);
                        }
                    }

                    if let Ok(mut lock) = wmi_sensor_data_clone.lock() {
                        *lock = (sensor_result, is_admin);
                    }

                    // Power stats collection (every 3 seconds)
                    if last_power_tick.elapsed() >= Duration::from_secs(3) {
                         let battery = if let Some(ref mgr) = battery_manager {
                             background_power_collector_thread.collect_battery(mgr)
                         } else {
                             None
                         };
                         let plans = background_power_collector_thread.get_power_plans();
                         if let Ok(mut lock) = power_data_clone.lock() {
                             *lock = (battery, plans);
                         }
                         last_power_tick = Instant::now();
                    }

                    // Disk analytics (every 2 seconds)
                    if let Some(ref mut disk_coll) = disk_collector {
                        if last_disk_tick.elapsed() >= Duration::from_secs(2) {
                            let pdh_stats = disk_coll.collect_pdh();
                            let smart_stats = if let Some(ref wmi) = wmi_conn {
                                DiskCollector::collect_smart(wmi)
                            } else {
                                HashMap::new()
                            };

                            let mut combined = HashMap::new();
                            for (name, (lat, act, q)) in pdh_stats {
                                let mut health = None;
                                let mut tbw = None;
                                let mut temp = None;
                                
                                // Try to match "0 C:" or similar to SMART names
                                if let Some((h, t, tmp)) = smart_stats.get(&name).or_else(|| {
                                    // Try fuzzy match (e.g., if PDH is "0 C:" and SMART is something else)
                                    // Usually "0" or "C:" works
                                    name.split(' ').next().and_then(|n| smart_stats.get(n))
                                }) {
                                    health = Some(*h);
                                    tbw = Some(*t);
                                    temp = Some(*tmp);
                                }

                                combined.insert(name, (lat, act, q, health, tbw, temp));
                            }

                            if let Ok(mut lock) = disk_data_clone.lock() {
                                *lock = combined;
                            }
                            last_disk_tick = Instant::now();
                        }
                    }

                    // Network stats collection (every tick)
                    network_collector_thread.update();
                    dns_tick += 1;
                    if dns_tick >= 10 { // Every 5 seconds
                        network_collector_thread.resolve_pending_dns();
                        dns_tick = 0;
                    }

                    let mut total_rx_calc = 0.0;
                    let mut total_tx_calc = 0.0;
                    for stats in network_collector_thread.process_stats.values() {
                        total_rx_calc += stats.download_speed;
                        total_tx_calc += stats.upload_speed;
                    }
                    if let Ok(mut lock) = network_data_clone.lock() {
                        *lock = (total_rx_calc, total_tx_calc, network_collector_thread.process_stats.values().cloned().collect(), network_collector_thread.active_connections.clone());
                    }

                    // Geek Tools collection (every 30 seconds)
                    if last_geek_tick.elapsed() >= Duration::from_secs(30) {
                        if let Ok(services) = service_collector.get_services() {
                            if let Ok(mut lock) = service_data_clone.lock() {
                                *lock = services;
                            }
                        }
                        let startups = startup_manager.get_startup_items();
                        if let Ok(mut lock) = startup_data_clone.lock() {
                            *lock = startups;
                        }
                        last_geek_tick = Instant::now();
                    }

                    thread::sleep(Duration::from_millis(500));
                }
            });

            let static_data = StaticData {
                cpu_brand: sys.cpus().first().map(|c| c.brand().to_string()).unwrap_or_default(),
                cpu_count: sys.cpus().len(),
                mem_total: sys.total_memory(),
                swap_total: sys.total_swap(),
                hostname: sysinfo::System::host_name().unwrap_or_default(),
                os_name: sysinfo::System::name().unwrap_or_default(),
            };

            Self { 
                sys, disks, networks, components, 
                gpu_collector, power_collector, 
                network_collector, 
                power_data, network_data, wmi_sensor_data, disk_data,
                service_data, startup_data,
                static_data,
            }
        }

        #[cfg(not(windows))]
        {
            let static_data = StaticData {
                cpu_brand: sys.cpus().first().map(|c| c.brand().to_string()).unwrap_or_default(),
                cpu_count: sys.cpus().len(),
                mem_total: sys.total_memory(),
                swap_total: sys.total_swap(),
                hostname: sysinfo::System::host_name().unwrap_or_default(),
                os_name: sysinfo::System::name().unwrap_or_default(),
            };

            Self { 
                sys, disks, networks, components, gpu_collector, power_collector, 
                network_collector: crate::network::NetworkCollector::new(), 
                power_data, network_data,
                static_data,
            }
        }
    }

    /// Fast update — only CPU usage, memory, and network counters.
    /// Called by Worker A every 500ms.
    pub fn update_fast(&mut self) -> FastStats {
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        self.networks.refresh();

        let load = System::load_average();
        FastStats {
            cpu_usage: self.sys.cpus().iter().map(|cpu| cpu.cpu_usage()).collect(),
            mem_used: self.sys.used_memory(),
            mem_available: self.sys.available_memory(),
            swap_used: self.sys.used_swap(),
            uptime: System::uptime(),
            load_avg: (load.one, load.five, load.fifteen),
            networks: self.networks.iter().map(|(name, data)| {
                (name.clone(), data.received(), data.transmitted())
            }).collect(),
        }
    }

    /// Process enumeration — only called when Processes tab is active.
    pub fn update_processes(&mut self) -> Vec<(i32, String, f64, u64, u64, u64)> {
        self.sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
        let mut processes: Vec<_> = self.sys.processes().iter().map(|(pid, process)| {
            let disk = process.disk_usage();
            (
                pid.as_u32() as i32,
                process.name().to_string_lossy().to_string(),
                process.cpu_usage() as f64,
                process.memory(),
                disk.read_bytes,
                disk.written_bytes,
            )
        }).collect();
        processes.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
        processes
    }

    pub fn update(&mut self) -> SystemStats {
        self.sys.refresh_all();
        
        self.disks.refresh_list();
        self.networks.refresh_list();
        self.components.refresh_list();

        let cpu_usage = self.sys.cpus().iter().map(|cpu| cpu.cpu_usage()).collect();
        let cpu_brand = self.static_data.cpu_brand.clone();
        
        let mem_total = self.sys.total_memory();
        let mem_used = self.sys.used_memory();
        let mem_available = self.sys.available_memory();
        let swap_total = self.sys.total_swap();
        let swap_used = self.sys.used_swap();
        
        let uptime = System::uptime();
        let load = System::load_average();
        let load_avg = (load.one, load.five, load.fifteen);

        let disk_metrics = {
            #[cfg(windows)]
            {
                if let Ok(lock) = self.disk_data.lock() {
                    lock.clone()
                } else {
                    HashMap::new()
                }
            }
            #[cfg(not(windows))]
            {
                HashMap::<String, (f64, f32, u32, Option<f32>, Option<f64>, Option<f32>)>::new()
            }
        };

        let disks = self.disks.iter()
            .filter(|disk| disk.total_space() > 0)
            .map(|disk| {
                let name = disk.name().to_string_lossy().to_string();
                let metrics = {
                    #[cfg(windows)]
                    {
                        let name_trimmed = name.trim_end_matches(':');
                        disk_metrics.iter()
                            .find(|(k, _)| k.contains(name_trimmed))
                            .map(|(_, v)| v.clone())
                    }
                    #[cfg(not(windows))]
                    {
                        None::<(f64, f32, u32, Option<f32>, Option<f64>, Option<f32>)>
                    }
                };

                DiskInfo {
                    name,
                    mount_point: disk.mount_point().to_string_lossy().to_string(),
                    total: disk.total_space(),
                    used: disk.total_space() - disk.available_space(),
                    file_system: disk.file_system().to_string_lossy().to_string(),
                    kind: match disk.kind() {
                        sysinfo::DiskKind::SSD => "SSD".to_string(),
                        sysinfo::DiskKind::HDD => "HDD".to_string(),
                        _ => "Unknown".to_string(),
                    },
                    is_removable: disk.is_removable(),
                    avg_latency_ms: metrics.as_ref().map(|m| m.0).unwrap_or(0.0),
                    active_time_pct: metrics.as_ref().map(|m| m.1).unwrap_or(0.0),
                    queue_depth: metrics.as_ref().map(|m| m.2).unwrap_or(0),
                    health_pct: metrics.as_ref().and_then(|m| m.3),
                    tbw_gb: metrics.as_ref().and_then(|m| m.4),
                    temperature: metrics.as_ref().and_then(|m| m.5),
                }
        }).collect();

        let networks = self.networks.iter().map(|(name, data)| {
            (name.clone(), data.received(), data.transmitted())
        }).collect();

        let mut processes: Vec<_> = self.sys.processes().iter().map(|(pid, process)| {
            let disk = process.disk_usage();
            (
                pid.as_u32() as i32, 
                process.name().to_string_lossy().to_string(), 
                process.cpu_usage() as f64, 
                process.memory(),
                disk.read_bytes,
                disk.written_bytes,
            )
        }).collect();
        
        processes.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));

        let (sensor_data_result, is_admin) = {
            #[cfg(windows)]
            {
                let (res, admin) = self.wmi_sensor_data.lock().unwrap().clone();
                match res {
                    Ok(mut data) => {
                        // Merge sysinfo components
                        for component in &self.components {
                            let temp = component.temperature();
                            if temp > 0.0 {
                                data.temperatures.entry(component.label().to_string()).or_insert(temp);
                            }
                        }
                        (Ok(data), admin)
                    },
                    Err(e) => (Err(e), admin),
                }
            }
            #[cfg(not(windows))]
            {
                 // ... existing non-windows logic
                 let mut data = ExtendedSensorData::default();
                 (Ok(data), false)
            }
        };

        let gpus = self.gpu_collector.collect();
        let (battery, power_plans) = {
            if let Ok(lock) = self.power_data.lock() {
                lock.clone()
            } else {
                (None, Vec::new())
            }
        };

        let (total_rx_speed, total_tx_speed, process_network, network_connections) = {
            if let Ok(lock) = self.network_data.lock() {
                lock.clone()
            } else {
                (0.0, 0.0, Vec::new(), Vec::new())
            }
        };

        let (services, startup_items) = {
            let s = if let Ok(lock) = self.service_data.lock() { lock.clone() } else { Vec::new() };
            let st = if let Ok(lock) = self.startup_data.lock() { lock.clone() } else { Vec::new() };
            (s, st)
        };

        SystemStats {
            cpu_usage,
            cpu_brand,
            mem_total,
            mem_used,
            mem_available,
            swap_total,
            swap_used,
            uptime,
            load_avg,
            disks,
            networks,
            sensor_data_result,
            processes,
            gpus,
            battery,
            power_plans,
            total_rx_speed,
            total_tx_speed,
            process_network,
            network_connections,
            is_admin,
            services,
            startup_items,
        }
    }
}

#[cfg(windows)]
#[allow(dead_code)]
fn get_nvidia_gpu_temperatures() -> HashMap<String, f32> {
    let mut temperatures = HashMap::new();
    let mut cmd = std::process::Command::new("nvidia-smi.exe");
    cmd.arg("--query-gpu=name,temperature.gpu").arg("--format=csv,noheader");

    if let Ok(output) = cmd.output() {
        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            for line in stdout.lines() {
                if let Some((name, temp_str)) = line.rsplit_once(',') {
                    if let Ok(temp) = temp_str.trim().parse::<f32>() {
                        temperatures.insert(format!("GPU: {}", name.trim()), temp);
                    }
                }
            }
        }
    }
    temperatures
}

#[cfg(windows)]
fn parse_lhm_sensor_name(identifier: &str, name: &str) -> String {
    // Identifier format: /intelcpu/0/temperature/0
    let parts: Vec<&str> = identifier.trim_start_matches('/').split('/').collect();
    
    match parts.as_slice() {
        // CPU Temperatures
        ["amdcpu" | "intelcpu", _, "temperature", idx_str] => {
             // Try to parse index
             if let Ok(_idx) = idx_str.parse::<i32>() {
                 if name.contains("Core") {
                     if name.starts_with("Core") {
                         format!("CPU {}", name)
                     } else {
                         name.to_string()
                     }
                 } else if name.contains("Package") || name.contains("Total") {
                     "CPU Package".to_string()
                 } else if name.contains("CCD") {
                     format!("CPU {}", name)
                 } else {
                     name.to_string()
                 }
             } else {
                 name.to_string()
             }
        },
        // GPU
        ["gpu" | "nvidia" | "amd" | "atigpu", ..] => {
            if name.contains("Hotspot") {
                "GPU Hotspot".to_string()
            } else if name.contains("Core") || name.contains("GPU") {
                 "GPU Core".to_string()
            } else {
                format!("GPU {}", name)
            }
        },
        // Fans?
        [.., "fan", _] | [.., "control", _] => {
            if name.contains("Fan") {
                name.to_string()
            } else {
                format!("Fan {}", name)
            }
        },
        _ => name.to_string(),
    }
}

#[allow(dead_code)]
#[cfg(windows)]
fn variant_to_i64(v: Variant) -> Option<i64> {
    match v {
        Variant::I1(n) => Some(n as i64),
        Variant::I2(n) => Some(n as i64),
        Variant::I4(n) => Some(n as i64),
        Variant::I8(n) => Some(n),
        Variant::UI1(n) => Some(n as i64),
        Variant::UI2(n) => Some(n as i64),
        Variant::UI4(n) => Some(n as i64),
        Variant::UI8(n) => Some(n as i64),
        _ => None,
    }
}

#[allow(dead_code)]
#[cfg(windows)]
fn variant_to_f64(v: Variant) -> Option<f64> {
    match v {
        Variant::R4(n) => Some(n as f64),
        Variant::R8(n) => Some(n),
        Variant::I1(n) => Some(n as f64),
        Variant::I2(n) => Some(n as f64),
        Variant::I4(n) => Some(n as f64),
        Variant::I8(n) => Some(n as f64),
        Variant::UI1(n) => Some(n as f64),
        Variant::UI2(n) => Some(n as f64),
        Variant::UI4(n) => Some(n as f64),
        Variant::UI8(n) => Some(n as f64),
        _ => None,
    }
}

#[allow(dead_code)]
#[cfg(windows)]
fn variant_to_string(v: Variant) -> Option<String> {
    match v {
        Variant::String(s) => Some(s),
        _ => None,
    }
}

#[allow(dead_code)]
#[cfg(windows)]
fn get_wmi_sensor_data(com_lib: &COMLibrary) -> std::result::Result<ExtendedSensorData, String> {
    let mut data = ExtendedSensorData::default();

    // Try direct LHM DLL access first (most reliable)
    // Note: get_lhm_direct_sensor_data now returns (Result, bool), so we need to handle that.
    if let (Ok(lhm_data), _) = get_lhm_direct_sensor_data() {
        data = lhm_data;
    }

    // Also try WMI sources as fallback
    if let Ok(wmi_con) = WMIConnection::with_namespace_path(r"root\WMI", com_lib.clone()) {
        if let Ok(results) = wmi_con.raw_query::<HashMap<String, Variant>>("SELECT CurrentTemperature, InstanceName FROM MSAcpi_ThermalZoneTemperature") {
            for mut res in results {
                let temp_val = res.remove("CurrentTemperature").and_then(variant_to_i64).unwrap_or(0) as u32;
                let name_val = res.remove("InstanceName").and_then(variant_to_string).unwrap_or_default();
                let temp_c = (temp_val as f32 / 10.0) - 273.15;
                if temp_c > 1.0 && temp_c < 150.0 {
                    data.temperatures.entry(format!("TZ:{}", name_val)).or_insert(temp_c);
                }
            }
        }
    }
    
    if let Ok(wmi_con_cimv2) = WMIConnection::with_namespace_path(r"root\CIMV2", com_lib.clone()) {
        if let Ok(temp_probe_results) = wmi_con_cimv2.raw_query::<HashMap<String, Variant>>("SELECT Name, CurrentReading FROM Win32_TemperatureProbe") {
            for mut res in temp_probe_results {
                let name = res.remove("Name").and_then(variant_to_string).unwrap_or_default();
                let reading = res.remove("CurrentReading").and_then(variant_to_i64).unwrap_or(0) as i32;
                if reading > 0 { data.temperatures.entry(name).or_insert(reading as f32); }
            }
        }

        if let Ok(fan_results) = wmi_con_cimv2.raw_query::<HashMap<String, Variant>>("SELECT Name, DesiredSpeed FROM Win32_Fan") {
            for mut res in fan_results {
                let name = res.remove("Name").and_then(variant_to_string).unwrap_or_default();
                let speed = res.remove("DesiredSpeed").and_then(variant_to_i64).unwrap_or(0) as u32;
                if speed > 0 { data.fans.entry(name).or_insert(speed); }
            }
        }
    }
    
    Ok(data)
}

#[cfg(windows)]
fn get_lenovo_sensor_data() -> (std::result::Result<ExtendedSensorData, String>, bool) {
    use serde::Deserialize;
    #[derive(Deserialize, Debug)]
    struct LenovoSensor {
        #[serde(rename = "Id")]
        _id: String,
        #[serde(rename = "Name")]
        name: String,
        #[serde(rename = "Value")]
        value: f32,
        #[serde(rename = "Type")]
        sensor_type: String,
    }

    #[derive(Deserialize, Debug)]
    struct LenovoOutput {
        #[serde(rename = "IsAdmin")]
        is_admin: Option<bool>,
        sensors: Option<Vec<LenovoSensor>>,
    }

    let exe_path = std::env::current_exe().ok();
    let exe_dir = exe_path.as_ref().and_then(|p| p.parent());
    
    // Look for LenovoWatcher.exe
    let possible_paths = vec![
        exe_dir.map(|p| p.join("scripts").join("LenovoWatcher.exe")),
        exe_dir.map(|p| p.join("LenovoWatcher.exe")),
        Some(std::path::PathBuf::from("scripts/LenovoWatcher.exe")),
    ];
    
    let watcher_exe = possible_paths.into_iter().flatten().find(|p| p.exists());
    
    if watcher_exe.is_none() {
        return (Err("LenovoWatcher.exe not found".to_string()), false);
    }
    
    let exe = watcher_exe.unwrap();
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    let output = std::process::Command::new(&exe)
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    match output {
        Ok(out) => {
            if out.status.success() {
                let stdout = String::from_utf8_lossy(&out.stdout);
                // Parse JSON
                // Output format: {"IsAdmin":true, "sensors":[...]}
                match serde_json::from_str::<LenovoOutput>(&stdout) {
                    Ok(lenovo_output) => {
                        let is_admin = lenovo_output.is_admin.unwrap_or(false);
                        let mut data = ExtendedSensorData::default();
                        
                        if let Some(sensors) = lenovo_output.sensors {
                            for s in sensors {
                                match s.sensor_type.as_str() {
                                    "Temperature" => { data.temperatures.insert(s.name, s.value); },
                                    "Fan" => { data.fans.insert(s.name, s.value as u32); },
                                    _ => {}
                                }
                            }
                        }
                        (std::result::Result::Ok(data), is_admin)
                    },
                    Err(_) => (std::result::Result::Err("Failed to parse Lenovo JSON".to_string()), false)
                }
            } else {
                 (std::result::Result::Err("LenovoWatcher failed".to_string()), false)
            }
        },
        Err(_) => (std::result::Result::Err("Failed to run LenovoWatcher".to_string()), false)
    }
}
#[cfg(windows)]
pub struct DiskCollector {
    pdh_query: isize,
    latency_counter: isize,
    active_counter: isize,
    queue_counter: isize,
}

#[cfg(windows)]
impl DiskCollector {
    pub fn new() -> Option<Self> {
        unsafe {
            let mut query = 0;
            if PdhOpenQueryW(None, 0, &mut query) as u32 != ERROR_SUCCESS.0 {
                return None;
            }

            let mut latency = 0;
            let mut active = 0;
            let mut queue = 0;

            let path_latency: Vec<u16> = "\\PhysicalDisk(*)\\Avg. Disk sec/Transfer".encode_utf16().chain(std::iter::once(0)).collect();
            let path_active: Vec<u16> = "\\PhysicalDisk(*)\\% Idle Time".encode_utf16().chain(std::iter::once(0)).collect();
            let path_queue: Vec<u16> = "\\PhysicalDisk(*)\\Current Disk Queue Length".encode_utf16().chain(std::iter::once(0)).collect();

            let _ = PdhAddEnglishCounterW(query, PCWSTR(path_latency.as_ptr()), 0, &mut latency);
            let _ = PdhAddEnglishCounterW(query, PCWSTR(path_active.as_ptr()), 0, &mut active);
            let _ = PdhAddEnglishCounterW(query, PCWSTR(path_queue.as_ptr()), 0, &mut queue);

            let _ = PdhCollectQueryData(query);

            Some(Self {
                pdh_query: query,
                latency_counter: latency,
                active_counter: active,
                queue_counter: queue,
            })
        }
    }

    pub fn collect_pdh(&mut self) -> HashMap<String, (f64, f32, u32)> {
        let mut stats = HashMap::new();
        unsafe {
            if PdhCollectQueryData(self.pdh_query) as u32 != ERROR_SUCCESS.0 {
                return stats;
            }

            // Latency
            self.collect_array(self.latency_counter, |name, val| {
                let entry = stats.entry(name).or_insert((0.0, 0.0, 0));
                entry.0 = val * 1000.0; // Convert to ms
            });

            // Active Time (100 - Idle)
            self.collect_array(self.active_counter, |name, val| {
                let entry = stats.entry(name).or_insert((0.0, 0.0, 0));
                entry.1 = (100.0 - val) as f32;
            });

            // Queue Length
            self.collect_array(self.queue_counter, |name, val| {
                let entry = stats.entry(name).or_insert((0.0, 0.0, 0));
                entry.2 = val as u32;
            });
        }
        stats
    }

    unsafe fn collect_array<F>(&self, counter: isize, mut f: F) 
    where F: FnMut(String, f64) 
    {
        let mut buffer_size = 0;
        let mut item_count = 0;
        let status = PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut buffer_size, &mut item_count, None);
        
        if status == PDH_MORE_DATA as u32 {
            let mut buffer = vec![0u8; buffer_size as usize];
            let items_ptr = buffer.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
            if PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut buffer_size, &mut item_count, Some(items_ptr)) as u32 == ERROR_SUCCESS.0 {
                let items = std::slice::from_raw_parts(items_ptr, item_count as usize);
                for item in items {
                    let name = String::from_utf16_lossy(std::slice::from_raw_parts(item.szName.0, (0..).take_while(|&i| *item.szName.0.add(i) != 0).count()));
                    if name != "_Total" {
                        f(name, item.FmtValue.Anonymous.doubleValue);
                    }
                }
            }
        }
    }

    pub fn collect_smart(wmi: &WMIConnection) -> HashMap<String, (f32, f64, f32)> {
        let mut map = HashMap::new();
        // Query MSStorageDriver_FailurePredictStatus for health
        // Query MSStorageDriver_FailurePredictData for detailed info is harder, let's stick to status first.
        // Actually, for TBW and Temp, let's try other classes.
        
        let results: Vec<HashMap<String, Variant>> = wmi.raw_query("SELECT InstanceName, PredictFailure, Reason FROM MSStorageDriver_FailurePredictStatus").unwrap_or_default();
        for res in results {
            if let (Some(Variant::String(name)), Some(Variant::Bool(fail))) = (res.get("InstanceName"), res.get("PredictFailure")) {
                let health = if *fail { 0.0 } else { 100.0 }; // Simplified
                let clean_name = name.split('_').next().unwrap_or(name).to_string();
                map.insert(clean_name, (health as f32, 0.0, 0.0));
            }
        }
        map
    }
}
