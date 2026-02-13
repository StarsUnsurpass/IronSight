use std::collections::HashMap;

#[cfg(windows)]
use windows::{
    core::*,
    Win32::Foundation::*,
    Win32::Graphics::Dxgi::*,
    Win32::System::Performance::*,
};

#[cfg(windows)]
use nvml_wrapper::Nvml;

#[derive(Debug, Clone, Default)]
pub struct GpuMemory {
    pub dedicated_usage: u64,
    pub dedicated_limit: u64,
    pub shared_usage: u64,
    pub shared_limit: u64,
}

#[derive(Debug, Clone, Default)]
pub struct GpuEngines {
    pub utilization_3d: f32,
    pub utilization_video: f32, // Encode + Decode
    pub utilization_copy: f32,
}

#[derive(Debug, Clone)]
pub struct GpuData {
    pub _luid: u64, // Combined LUID
    pub name: String,
    #[allow(dead_code)]
    pub vendor: String, // "NVIDIA", "AMD", "Intel", "Unknown"
    pub memory: GpuMemory,
    pub engines: GpuEngines,
    pub temperature: Option<f32>,
    pub fan_speed: Option<u32>,
    pub power_usage: Option<f32>,
}

#[cfg(windows)]
struct PdhHelper {
    query: isize,
    counter: isize,
}

#[cfg(windows)]
impl PdhHelper {
    fn new() -> Option<Self> {
        unsafe {
            let mut query = 0;
            if PdhOpenQueryW(None, 0, &mut query) as u32 != ERROR_SUCCESS.0 {
                return None;
            }

            let mut counter = 0;
            let path = "\\GPU Engine(*)\\Utilization Percentage";
            let path_utf16: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();

            if PdhAddEnglishCounterW(query, PCWSTR(path_utf16.as_ptr()), 0, &mut counter) as u32 != ERROR_SUCCESS.0 {
                let _ = PdhCloseQuery(query);
                return None;
            }
            
            let _ = PdhCollectQueryData(query) as u32;

            Some(Self { query, counter })
        }
    }

    fn collect(&mut self) -> HashMap<u64, GpuEngines> {
        let mut map: HashMap<u64, GpuEngines> = HashMap::new();
        
        unsafe {
            if PdhCollectQueryData(self.query) as u32 != ERROR_SUCCESS.0 {
                return map;
            }

            let mut buffer_size = 0;
            let mut item_count = 0;
            
            let status = PdhGetFormattedCounterArrayW(
                self.counter,
                PDH_FMT_DOUBLE,
                &mut buffer_size,
                &mut item_count,
                None
            );

            if status == PDH_MORE_DATA as u32 {
                let mut buffer = vec![0u8; buffer_size as usize];
                let items_ptr = buffer.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
                
                if PdhGetFormattedCounterArrayW(
                    self.counter,
                    PDH_FMT_DOUBLE,
                    &mut buffer_size,
                    &mut item_count,
                    Some(items_ptr)
                ) as u32 == ERROR_SUCCESS.0 {
                    let items = std::slice::from_raw_parts(items_ptr, item_count as usize);
                    
                    for item in items {
                        let name = String::from_utf16_lossy(
                            std::slice::from_raw_parts(
                                item.szName.0, 
                                (0..).take_while(|&i| *item.szName.0.add(i) != 0).count()
                            )
                        );
                        
                        if let Some((luid, engine_type)) = parse_pdh_instance_name(&name) {
                            let val = item.FmtValue.Anonymous.doubleValue as f32;
                            let entry = map.entry(luid).or_default();
                            
                            match engine_type.as_str() {
                                "3D" => entry.utilization_3d += val,
                                "VideoEncode" | "VideoDecode" => entry.utilization_video += val,
                                "Copy" | "Blit" => entry.utilization_copy += val,
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
        
        map
    }
}

#[cfg(windows)]
fn parse_pdh_instance_name(name: &str) -> Option<(u64, String)> {
    let parts: Vec<&str> = name.split('_').collect();
    if let Some(luid_idx) = parts.iter().position(|&s| s == "luid") {
        if luid_idx + 2 < parts.len() {
            let high_part_str = parts[luid_idx + 1].trim_start_matches("0x");
            let low_part_str = parts[luid_idx + 2].trim_start_matches("0x");
            
            if let (Ok(high), Ok(low)) = (u32::from_str_radix(high_part_str, 16), u32::from_str_radix(low_part_str, 16)) {
                 let luid = ((high as u64) << 32) | (low as u64);
                 
                 if let Some(eng_idx) = parts.iter().position(|&s| s == "engtype") {
                     if eng_idx + 1 < parts.len() {
                         return Some((luid, parts[eng_idx + 1].to_string()));
                     }
                 }
            }
        }
    }
    None
}

pub struct GpuCollector {
    #[cfg(windows)]
    dxgi_factory: Option<IDXGIFactory1>,
    #[cfg(windows)]
    pdh_helper: Option<PdhHelper>,
    #[cfg(windows)]
    nvml: Option<Nvml>,
}

impl GpuCollector {
    pub fn new() -> Self {
        #[cfg(windows)]
        {
            let dxgi_factory = unsafe { CreateDXGIFactory1().ok() };
            let nvml = Nvml::init().ok();
            let pdh_helper = PdhHelper::new();

            Self {
                dxgi_factory,
                pdh_helper,
                nvml,
            }
        }
        #[cfg(not(windows))]
        {
            Self {}
        }
    }

    pub fn collect(&mut self) -> Vec<GpuData> {
        let mut gpus = Vec::new();

        #[cfg(windows)]
        {
            let engine_usage_map = if let Some(pdh) = &mut self.pdh_helper {
                pdh.collect()
            } else {
                HashMap::new()
            };

            unsafe {
                if let Some(factory) = &self.dxgi_factory {
                    let mut adapter_index = 0;
                    while let Ok(adapter) = factory.EnumAdapters1(adapter_index) {
                        adapter_index += 1;

                        let desc = if let Ok(d) = adapter.GetDesc1() {
                            d
                        } else {
                            continue;
                        };

                        if (desc.Flags & 2) != 0 { continue; } 

                        let luid = ((desc.AdapterLuid.HighPart as u64) << 32) | (desc.AdapterLuid.LowPart as u64);

                        let name = String::from_utf16_lossy(&desc.Description)
                            .trim_matches(char::from(0))
                            .to_string();

                        let mut memory = GpuMemory::default();
                        
                        if let Ok(adapter3) = adapter.cast::<IDXGIAdapter3>() {
                             let mut mem_info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
                             if adapter3.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut mem_info).is_ok() {
                                 memory.dedicated_usage = mem_info.CurrentUsage;
                                 memory.dedicated_limit = mem_info.Budget;
                             }
                             if adapter3.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL, &mut mem_info).is_ok() {
                                 memory.shared_usage = mem_info.CurrentUsage;
                                 memory.shared_limit = mem_info.Budget;
                             }
                        } else {
                            memory.dedicated_limit = desc.DedicatedVideoMemory as u64;
                            memory.shared_limit = desc.SharedSystemMemory as u64;
                        }

                        let vendor = match desc.VendorId {
                            0x10DE => "NVIDIA",
                            0x1002 => "AMD",
                            0x8086 => "Intel",
                            _ => "Unknown",
                        }.to_string();

                        let engines = engine_usage_map.get(&luid).cloned().unwrap_or_default();

                        let mut temp = None;
                        let mut fan = None;
                        let mut power = None;

                        if vendor == "NVIDIA" {
                            if let Some(nvml) = &self.nvml {
                                if let Ok(device) = nvml.device_by_index(0) {
                                     if let Ok(t) = device.temperature(nvml_wrapper::enum_wrappers::device::TemperatureSensor::Gpu) {
                                         temp = Some(t as f32);
                                     }
                                     if let Ok(f) = device.fan_speed(0) {
                                         fan = Some(f);
                                     }
                                     if let Ok(p) = device.power_usage() {
                                         power = Some(p as f32 / 1000.0);
                                     }
                                }
                            }
                        }

                        let gpu = GpuData {
                            _luid: luid,
                            name,
                            vendor,
                            memory,
                            engines,
                            temperature: temp,
                            fan_speed: fan,
                            power_usage: power,
                        };
                        
                        gpus.push(gpu);
                    }
                }
            }
        }

        gpus
    }
}
