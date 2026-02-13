use windows::core::*;
use windows::Win32::System::Services::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ServiceInfo {
    pub name: String,
    pub display_name: String,
    pub status: String,
    pub start_type: String,
    pub pid: Option<u32>,
    pub binary_path: Option<String>,
    pub description: Option<String>,
    pub dependencies: Vec<String>,
}

pub struct ServiceCollector {}

impl ServiceCollector {
    pub fn new() -> Self {
        Self {}
    }

    pub fn get_services(&self) -> std::result::Result<Vec<ServiceInfo>, String> {
        unsafe {
            let scm = OpenSCManagerW(None, None, SC_MANAGER_ENUMERATE_SERVICE | SC_MANAGER_CONNECT)
                .map_err(|e| format!("Failed to open SCM: {:?}", e))?;

            let mut bytes_needed = 0;
            let mut services_returned = 0;
            let mut resume_handle = 0;

            let _ = EnumServicesStatusExW(
                scm,
                SC_ENUM_PROCESS_INFO,
                SERVICE_WIN32,
                SERVICE_STATE_ALL,
                None,
                &mut bytes_needed,
                &mut services_returned,
                Some(&mut resume_handle),
                None,
            );

            let mut buffer = vec![0u8; bytes_needed as usize];
            EnumServicesStatusExW(
                scm,
                SC_ENUM_PROCESS_INFO,
                SERVICE_WIN32,
                SERVICE_STATE_ALL,
                Some(&mut buffer),
                &mut bytes_needed,
                &mut services_returned,
                Some(&mut resume_handle),
                None,
            ).map_err(|e| format!("Failed to enumerate services: {:?}", e))?;

            let services = std::slice::from_raw_parts(
                buffer.as_ptr() as *const ENUM_SERVICE_STATUS_PROCESSW,
                services_returned as usize,
            );

            let mut results = Vec::new();
            for s in services {
                results.push(ServiceInfo {
                    name: s.lpServiceName.to_string().unwrap_or_default(),
                    display_name: s.lpDisplayName.to_string().unwrap_or_default(),
                    status: self.status_to_string(s.ServiceStatusProcess.dwCurrentState.0),
                    start_type: "Unknown".to_string(),
                    pid: if s.ServiceStatusProcess.dwProcessId > 0 { Some(s.ServiceStatusProcess.dwProcessId) } else { None },
                    binary_path: None,
                    description: None,
                    dependencies: Vec::new(),
                });
            }

            let _ = CloseServiceHandle(scm);
            Ok(results)
        }
    }

    #[allow(dead_code)]
    pub fn get_service_details(&self, service_name: &str) -> std::result::Result<ServiceInfo, String> {
        unsafe {
            let scm = OpenSCManagerW(None, None, SC_MANAGER_CONNECT)
                .map_err(|e| format!("Failed to connect to SCM: {:?}", e))?;
            
            let name_h: Vec<u16> = service_name.encode_utf16().chain(Some(0)).collect();
            let service = OpenServiceW(scm, PCWSTR(name_h.as_ptr()), SERVICE_QUERY_CONFIG | SERVICE_QUERY_STATUS)
                .map_err(|e| format!("Failed to open service: {:?}", e))?;

            let mut bytes_needed = 0;
            let _ = QueryServiceConfigW(service, None, 0, &mut bytes_needed);
            
            let mut config_buf = vec![0u8; bytes_needed as usize];
            QueryServiceConfigW(service, Some(config_buf.as_mut_ptr() as *mut _), bytes_needed, &mut bytes_needed)
                .map_err(|e| format!("Failed to query config: {:?}", e))?;
            
            let config = &*(config_buf.as_ptr() as *const QUERY_SERVICE_CONFIGW);
            
            let status = {
                let mut s = SERVICE_STATUS_PROCESS::default();
                let mut b = 0;
                let s_ptr = &mut s as *mut _ as *mut u8;
                let s_slice = std::slice::from_raw_parts_mut(s_ptr, std::mem::size_of::<SERVICE_STATUS_PROCESS>());
                QueryServiceStatusEx(service, SC_STATUS_PROCESS_INFO, Some(s_slice), &mut b)
                    .map_err(|e| format!("Failed to query status: {:?}", e))?;
                s
            };

            let info = ServiceInfo {
                name: service_name.to_string(),
                display_name: config.lpDisplayName.to_string().unwrap_or_default(),
                status: self.status_to_string(status.dwCurrentState.0),
                start_type: self.start_type_to_string(config.dwStartType.0),
                pid: if status.dwProcessId > 0 { Some(status.dwProcessId) } else { None },
                binary_path: Some(config.lpBinaryPathName.to_string().unwrap_or_default()),
                description: None,
                dependencies: config.lpDependencies.to_string().unwrap_or_default()
                    .split('\0').filter(|s| !s.is_empty()).map(|s| s.to_string()).collect(),
            };

            let _ = CloseServiceHandle(service);
            let _ = CloseServiceHandle(scm);
            Ok(info)
        }
    }

    pub fn control_service(&self, service_name: &str, action: &str) -> std::result::Result<(), String> {
        unsafe {
            let scm = OpenSCManagerW(None, None, SC_MANAGER_CONNECT)
                .map_err(|e| format!("Failed to connect to SCM: {:?}", e))?;

            let access = match action {
                "start" => SERVICE_START,
                "stop" | "restart" => SERVICE_STOP | SERVICE_START | SERVICE_QUERY_STATUS,
                _ => return Err("Invalid action".to_string()),
            };

            let name_h: Vec<u16> = service_name.encode_utf16().chain(Some(0)).collect();
            let service = OpenServiceW(scm, PCWSTR(name_h.as_ptr()), access)
                .map_err(|e| {
                    if e.code().0 as u32 == 0x80070005 { // E_ACCESSDENIED
                        "Access Denied: Please run as Administrator".to_string()
                    } else {
                        format!("Failed to open service: {:?}", e)
                    }
                })?;

            match action {
                "start" => {
                    StartServiceW(service, None).map_err(|e| format!("Failed to start: {:?}", e))?;
                }
                "stop" | "restart" => {
                    let mut status = SERVICE_STATUS::default();
                    ControlService(service, SERVICE_CONTROL_STOP, &mut status).map_err(|e| format!("Failed to stop: {:?}", e))?;
                    
                    if action == "restart" {
                        // Poll until stopped
                        for _ in 0..10 {
                            let mut s = SERVICE_STATUS_PROCESS::default();
                            let mut b = 0;
                            let s_ptr = &mut s as *mut _ as *mut u8;
                            let s_slice = std::slice::from_raw_parts_mut(s_ptr, std::mem::size_of::<SERVICE_STATUS_PROCESS>());
                            let _ = QueryServiceStatusEx(service, SC_STATUS_PROCESS_INFO, Some(s_slice), &mut b);
                            if s.dwCurrentState == SERVICE_STOPPED { break; }
                            std::thread::sleep(std::time::Duration::from_millis(500));
                        }
                        StartServiceW(service, None).map_err(|e| format!("Failed to start after stop: {:?}", e))?;
                    }
                }
                _ => unreachable!(),
            }

            let _ = CloseServiceHandle(service);
            let _ = CloseServiceHandle(scm);
            Ok(())
        }
    }

    fn status_to_string(&self, state: u32) -> String {
        match state {
            1 => "Stopped".to_string(), // SERVICE_STOPPED
            2 => "StartPending".to_string(),
            3 => "StopPending".to_string(),
            4 => "Running".to_string(),
            5 => "ContinuePending".to_string(),
            6 => "PausePending".to_string(),
            7 => "Paused".to_string(),
            _ => format!("Unknown({})", state),
        }
    }

    #[allow(dead_code)]
    fn start_type_to_string(&self, t: u32) -> String {
        match t {
            0 => "Boot".to_string(),
            1 => "System".to_string(),
            2 => "Auto".to_string(),
            3 => "Manual".to_string(),
            4 => "Disabled".to_string(),
            _ => format!("Unknown({})", t),
        }
    }
}
