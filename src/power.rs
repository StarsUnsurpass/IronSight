use std::process::Command;


#[derive(Debug, Clone, Default)]
pub struct BatteryData {
    pub percentage: f32,
    pub state: String, // Charging, Discharging, Full, Unknown
    #[allow(dead_code)]
    pub time_remaining: Option<u64>, // Seconds
    pub voltage: Option<f32>, // Volts
    pub energy_rate: Option<f32>, // Watts
    #[allow(dead_code)]
    pub design_capacity: Option<u32>, // mWh
    #[allow(dead_code)]
    pub full_capacity: Option<u32>, // mWh
    pub health: Option<f32>, // Percentage
    #[allow(dead_code)]
    pub cycle_count: Option<u32>,
}

#[derive(Debug, Clone, Default)]
pub struct PowerPlan {
    pub guid: String,
    pub name: String,
    pub is_active: bool,
}

#[derive(Clone)]
pub struct PowerCollector {
}

impl PowerCollector {
    pub fn new() -> Self {
        Self {}
    }

    pub fn collect_battery(&mut self, manager: &battery::Manager) -> Option<BatteryData> {
        #[cfg(windows)]
        {
            if let Ok(mut batteries) = manager.batteries() {
                if let Some(Ok(battery)) = batteries.next() {
                        let health = if battery.energy_full_design().get::<battery::units::energy::milliwatt_hour>() > 0.0 {
                            Some((battery.energy_full().get::<battery::units::energy::milliwatt_hour>() / 
                                  battery.energy_full_design().get::<battery::units::energy::milliwatt_hour>() * 100.0) as f32)
                        } else {
                            None
                        };

                        return Some(BatteryData {
                            percentage: battery.state_of_charge().get::<battery::units::ratio::percent>() as f32,
                            state: format!("{:?}", battery.state()),
                            time_remaining: battery.time_to_empty().map(|t| t.get::<battery::units::time::second>() as u64)
                                            .or_else(|| battery.time_to_full().map(|t| t.get::<battery::units::time::second>() as u64)),
                            voltage: Some(battery.voltage().get::<battery::units::electric_potential::volt>() as f32),
                            energy_rate: Some(battery.energy_rate().get::<battery::units::power::watt>() as f32),
                            design_capacity: Some(battery.energy_full_design().get::<battery::units::energy::milliwatt_hour>() as u32),
                            full_capacity: Some(battery.energy_full().get::<battery::units::energy::milliwatt_hour>() as u32),
                            health,
                            cycle_count: battery.cycle_count(),
                        });
                }
            }
        }
        None
    }

    pub fn get_power_plans(&self) -> Vec<PowerPlan> {
        let mut plans = Vec::new();
        #[cfg(windows)]
        {
            let output = Command::new("powercfg").arg("/list").output();
            if let Ok(out) = output {
                // Read as GBK since Windows CMD on Chinese OS uses it
                let (res, _, has_errors) = encoding_rs::GBK.decode(&out.stdout);
                let stdout = if !has_errors { 
                    res.into_owned() 
                } else { 
                    String::from_utf8_lossy(&out.stdout).into_owned() 
                };

                for line in stdout.lines() {
                    let line = line.trim();
                    if line.contains("GUID") {
                        let is_active = line.contains("*");
                        
                        // Extract GUID (between : and ()
                        if let Some(pos) = line.find(':') {
                            let after_colon = &line[pos+1..].trim();
                            if let Some(space_pos) = after_colon.find(' ') {
                                let guid = after_colon[..space_pos].trim().to_string();
                                
                                // Extract Name (between ()
                                let name = if let Some(open_par) = after_colon.find('(') {
                                    if let Some(close_par) = after_colon.rfind(')') {
                                        after_colon[open_par+1..close_par].trim().to_string()
                                    } else {
                                        after_colon[open_par+1..].trim().to_string()
                                    }
                                } else {
                                    "Unknown Plan".to_string()
                                };

                                plans.push(PowerPlan {
                                    guid,
                                    name,
                                    is_active,
                                });
                            }
                        }
                    }
                }
            }
        }
        plans
    }

    pub fn set_power_plan(&self, guid: &str) -> bool {
        #[cfg(windows)]
        {
            let output = Command::new("powercfg").arg("/setactive").arg(guid).status();
            output.is_ok() && output.unwrap().success()
        }
        #[cfg(not(windows))]
        {
            let _ = guid;
            false
        }
    }
}
