use std::collections::HashMap;
use std::time::Instant;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};

#[cfg(windows)]
use windows::Win32::Networking::WinSock::AF_INET;
#[cfg(windows)]
use windows::Win32::NetworkManagement::IpHelper::*;
#[cfg(windows)]
use windows::Win32::Foundation::*;

#[derive(Debug, Clone, Default)]
pub struct ProcessNetworkStats {
    pub pid: u32,
    pub download_speed: f64, // Bytes per second
    pub upload_speed: f64,   // Bytes per second
    #[allow(dead_code)]
    pub total_download: u64,
    #[allow(dead_code)]
    pub total_upload: u64,
    pub connection_count: u32,
}

#[derive(Debug, Clone)]
pub struct ConnectionInfo {
    pub protocol: String,
    pub local_addr: String,
    pub local_port: u16,
    pub remote_addr: String,
    pub remote_port: u16,
    pub state: String,
    pub pid: u32,
    #[allow(dead_code)]
    pub remote_domain: Option<String>,
}

use trust_dns_resolver::config::*;
use trust_dns_resolver::Resolver;
use lru::LruCache;
use std::num::NonZeroUsize;

#[derive(Clone)]
pub struct NetworkCollector {
    last_sample_time: Instant,
    #[allow(dead_code)]
    last_connection_stats: HashMap<(IpAddr, u16, IpAddr, u16), (u64, u64)>,
    pub process_stats: HashMap<u32, ProcessNetworkStats>,
    pub active_connections: Vec<ConnectionInfo>,
    dns_resolver: Arc<Resolver>,
    dns_cache: Arc<Mutex<LruCache<IpAddr, Option<String>>>>,
}

impl NetworkCollector {
    pub fn new() -> Self {
        let resolver = Resolver::new(ResolverConfig::default(), ResolverOpts::default()).unwrap();
        let cache = LruCache::new(NonZeroUsize::new(1000).unwrap());
        
        Self {
            last_sample_time: Instant::now(),
            last_connection_stats: HashMap::new(),
            process_stats: HashMap::new(),
            active_connections: Vec::new(),
            dns_resolver: Arc::new(resolver),
            dns_cache: Arc::new(Mutex::new(cache)),
        }
    }

    pub fn update(&mut self) {
        #[cfg(windows)]
        self.update_windows();
    }

    #[cfg(windows)]
    fn update_windows(&mut self) {
        let now = Instant::now();
        let duration = now.duration_since(self.last_sample_time).as_secs_f64();
        if duration < 0.1 { return; }

        let mut connections = Vec::new();
        let mut pid_map: HashMap<u32, (f64, f64, u32)> = HashMap::new();

        unsafe {
            let mut size = 0;
            // Get TCP Table
            let _ = GetExtendedTcpTable(None, &mut size, true, AF_INET.0 as u32, TCP_TABLE_OWNER_PID_ALL, 0);
            let mut buffer = vec![0u8; size as usize];
            if GetExtendedTcpTable(Some(buffer.as_mut_ptr() as *mut _), &mut size, true, AF_INET.0 as u32, TCP_TABLE_OWNER_PID_ALL, 0) == NO_ERROR.0 {
                let table = &*(buffer.as_ptr() as *const MIB_TCPTABLE_OWNER_PID);
                let rows = std::slice::from_raw_parts(table.table.as_ptr(), table.dwNumEntries as usize);
                
                for row in rows {
                    let local_addr = IpAddr::V4(std::net::Ipv4Addr::from(u32::from_be(row.dwLocalAddr)));
                    let local_port = u16::from_be(row.dwLocalPort as u16);
                    let remote_addr = IpAddr::V4(std::net::Ipv4Addr::from(u32::from_be(row.dwRemoteAddr)));
                    let remote_port = u16::from_be(row.dwRemotePort as u16);
                    let pid = row.dwOwningPid;

                    if remote_addr.is_unspecified() { continue; }

                    let state = match row.dwState {
                        1 => "CLOSED", 2 => "LISTEN", 3 => "SYN_SENT", 4 => "SYN_RCVD",
                        5 => "ESTAB", 6 => "FIN_WAIT1", 7 => "FIN_WAIT2", 8 => "CLOSE_WAIT",
                        9 => "CLOSING", 10 => "LAST_ACK", 11 => "TIME_WAIT", 12 => "DELETE",
                        _ => "UNKNOWN",
                    };

                    // DNS Resolution from cache or background
                    let mut remote_domain = None;
                    {
                        let mut cache = self.dns_cache.lock().unwrap();
                        if let Some(cached) = cache.get(&remote_addr) {
                            remote_domain = cached.clone();
                        } else if !remote_addr.is_loopback() {
                            cache.put(remote_addr, None); // Mark as pending
                        }
                    }

                    connections.push(ConnectionInfo {
                        protocol: "TCP".to_string(),
                        local_addr: local_addr.to_string(),
                        local_port,
                        remote_addr: remote_addr.to_string(),
                        remote_port,
                        state: state.to_string(),
                        pid,
                        remote_domain,
                    });

                    let entry = pid_map.entry(pid).or_insert((0.0, 0.0, 0));
                    entry.2 += 1;
                }
            }
        }

        self.process_stats.clear();
        for (pid, (_down, _up, count)) in pid_map {
            self.process_stats.insert(pid, ProcessNetworkStats {
                pid,
                download_speed: _down,
                upload_speed: _up,
                total_download: 0,
                total_upload: 0,
                connection_count: count,
            });
        }

        // Sort connections by state (ESTABLISHED first) then PID
        connections.sort_by(|a, b| {
            if a.state == b.state {
                a.pid.cmp(&b.pid)
            } else if a.state == "ESTAB" {
                std::cmp::Ordering::Less
            } else if b.state == "ESTAB" {
                std::cmp::Ordering::Greater
            } else {
                a.state.cmp(&b.state)
            }
        });

        self.active_connections = connections;
        self.last_sample_time = now;
    }

    pub fn resolve_pending_dns(&mut self) {
        let mut to_resolve = Vec::new();
        {
            let cache = self.dns_cache.lock().unwrap();
            for (ip, domain) in cache.iter() {
                if domain.is_none() {
                    to_resolve.push(*ip);
                }
            }
        }

        for ip in to_resolve {
            if let Ok(lookup) = self.dns_resolver.reverse_lookup(ip) {
                let mut cache = self.dns_cache.lock().unwrap();
                if let Some(name) = lookup.iter().next() {
                    let domain = name.to_utf8().trim_end_matches('.').to_string();
                    cache.put(ip, Some(domain));
                } else {
                    cache.put(ip, Some(ip.to_string()));
                }
            }
        }
    }
}
