use winreg::enums::*;
use winreg::RegKey;
use std::path::PathBuf;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct StartupItem {
    pub name: String,
    pub command: String,
    pub source: String, // Registry (HKCU/HKLM) or Folder
    pub enabled: bool,
    pub impact: String, // High, Medium, Low, N/A
}

pub struct StartupManager {
}

impl StartupManager {
    pub fn new() -> Self {
        Self {}
    }

    pub fn get_startup_items(&self) -> Vec<StartupItem> {
        let mut items = Vec::new();

        // 1. Registry HKCU
        self.scan_registry(HKEY_CURRENT_USER, "Software\\Microsoft\\Windows\\CurrentVersion\\Run", "Registry (HKCU)", &mut items);
        
        // 2. Registry HKLM
        self.scan_registry(HKEY_LOCAL_MACHINE, "Software\\Microsoft\\Windows\\CurrentVersion\\Run", "Registry (HKLM)", &mut items);

        // 3. Startup Folder (User)
        if let Some(mut path) = dirs::config_dir() {
            // Usually Roaming\Microsoft\Windows\Start Menu\Programs\Startup
            path.push("Microsoft");
            path.push("Windows");
            path.push("Start Menu");
            path.push("Programs");
            path.push("Startup");
            self.scan_folder(&path, "Startup Folder", &mut items);
        }

        items
    }

    fn scan_registry(&self, hkey: isize, subkey: &str, source: &str, items: &mut Vec<StartupItem>) {
        let hk = RegKey::predef(hkey as _);
        if let Ok(run_key) = hk.open_subkey(subkey) {
            for (name, val) in run_key.enum_values().flatten() {
                let cmd = val.to_string();
                items.push(StartupItem {
                    impact: self.estimate_impact(&name, &cmd, source),
                    name,
                    command: cmd,
                    source: source.to_string(),
                    enabled: true,
                });
            }
        }
    }

    fn scan_folder(&self, path: &PathBuf, source: &str, items: &mut Vec<StartupItem>) {
        if let Ok(entries) = std::fs::read_dir(path) {
            for entry in entries.flatten() {
                if let Ok(name) = entry.file_name().into_string() {
                    let cmd = entry.path().to_string_lossy().to_string();
                    items.push(StartupItem {
                        impact: self.estimate_impact(&name, &cmd, source),
                        name,
                        command: cmd,
                        source: source.to_string(),
                        enabled: true,
                    });
                }
            }
        }
    }

    #[allow(dead_code)]
    pub fn toggle_item(&self, _item: &StartupItem) -> Result<(), String> {
        // Implementation for disabling would involve moving to "AutorunsDisabled" 
        // or prefixing the registry name. For simplicity in first pass, we focus on listing.
        // TODO: Full toggle logic
        Err("Toggle not yet implemented".to_string())
    }

    fn estimate_impact(&self, name: &str, cmd: &str, source: &str) -> String {
        let cmd_lower = cmd.to_lowercase();
        let name_lower = name.to_lowercase();
        
        // High impact: Electron apps, heavy frameworks
        if cmd_lower.contains("electron") || cmd_lower.contains("cef") || 
           cmd_lower.contains("discord") || cmd_lower.contains("steam") ||
           cmd_lower.contains("teams") || cmd_lower.contains("chrome") ||
           cmd_lower.contains("slack") {
            return "High".to_string();
        }
        
        // HKLM items are often system-wide and heavier
        if source.contains("HKLM") {
            return "High".to_string();
        }

        // Medium impact: Most regular apps
        if cmd_lower.contains(".exe") || name_lower.contains("update") || name_lower.contains("helper") {
            return "Medium".to_string();
        }

        "Low".to_string()
    }
}
