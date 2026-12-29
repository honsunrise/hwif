//! Deep Windows native hardware telemetry probes (Win32 `iphlpapi`, DXGI, `SetupAPI`,
//! `GetLogicalProcessorInformationEx`, `IOCTL_STORAGE_QUERY_PROPERTY`, `K32EnumPageFilesW`,
//! HiDPI/EDID, security posture, and runtime environment).

#[cfg(feature = "nsh")]
use nsh_core::element::JsObject;
use serde::{Deserialize, Serialize};

use crate::edid::EdidInfo;

/// Physical storage drive descriptor queried via `IOCTL_STORAGE_QUERY_PROPERTY` and `IOCTL_DISK_PERFORMANCE`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "nsh", derive(JsObject))]
pub struct WindowsPhysicalDisk {
    /// Device path (for example `"\\\\.\\PhysicalDrive0"`).
    pub device_path: String,
    /// Storage hardware model string.
    pub model: Option<String>,
    /// Storage hardware serial number.
    pub serial: Option<String>,
    /// Storage firmware revision.
    pub firmware: Option<String>,
    /// Bus type string (`"nvme"`, `"sata"`, `"usb"`, `"sas"`, `"scsi"`, `"virtual"`, ...).
    pub bus_type: Option<String>,
    /// `true` when the drive incurs no seek penalty (SSD/NVMe), `false` for rotational HDD.
    pub is_ssd: Option<bool>,
    /// Whether the media is removable.
    pub removable: bool,
    /// Cumulative read operations from `IOCTL_DISK_PERFORMANCE`, when readable.
    pub reads_completed: Option<u64>,
    /// Cumulative write operations from `IOCTL_DISK_PERFORMANCE`, when readable.
    pub writes_completed: Option<u64>,
    /// Cumulative bytes read from `IOCTL_DISK_PERFORMANCE`, when readable.
    pub read_bytes: Option<u64>,
    /// Cumulative bytes written from `IOCTL_DISK_PERFORMANCE`, when readable.
    pub write_bytes: Option<u64>,
}

/// DXGI graphics adapter descriptor (`DXGI_ADAPTER_DESC1`) with accurate 64-bit VRAM sizes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "nsh", derive(JsObject))]
pub struct WindowsDxgiAdapter {
    /// Adapter description string (for example `"NVIDIA GeForce RTX 4090"`).
    pub name: String,
    /// PCI vendor ID.
    pub vendor_id: u32,
    /// PCI device ID.
    pub device_id: u32,
    /// Dedicated video memory in bytes (accurate above 4 GiB).
    pub dedicated_vram_bytes: u64,
    /// Shared system memory available to the GPU in bytes.
    pub shared_system_memory_bytes: u64,
    /// Whether this adapter is a software rasterizer (for example Microsoft Basic Render Driver).
    pub is_software: bool,
}

/// Windows CPU physical topology, cache hierarchy, and ISA feature summary.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "nsh", derive(JsObject))]
pub struct WindowsCpuTopology {
    /// Number of physical processor cores.
    pub physical_cores: Option<u32>,
    /// Number of NUMA nodes.
    pub numa_nodes: Option<u32>,
    /// L1 instruction cache size in bytes (per core).
    pub l1i_cache_bytes: Option<u64>,
    /// L1 data cache size in bytes (per core).
    pub l1d_cache_bytes: Option<u64>,
    /// L2 cache size in bytes (per core or cluster).
    pub l2_cache_bytes: Option<u64>,
    /// L3 cache size in bytes (per socket/cluster).
    pub l3_cache_bytes: Option<u64>,
    /// Distinct core efficiency classes reported (for example `2` for hybrid P+E cores).
    pub efficiency_classes: Option<u32>,
    /// Detected CPU ISA feature flags.
    pub features: Vec<String>,
    /// Sampled overall CPU utilization percentage (`0.0..=100.0`).
    pub usage_percent: Option<f64>,
}

/// Actual Windows pagefile allocation and usage from `K32EnumPageFilesW`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "nsh", derive(JsObject))]
pub struct WindowsPagefileUsage {
    /// Total allocated pagefile size across all pagefiles in bytes.
    pub total_bytes: u64,
    /// Currently used pagefile space in bytes.
    pub used_bytes: u64,
    /// Peak observed pagefile usage in bytes.
    pub peak_bytes: u64,
}

/// Monitor DPI, desktop coordinates, and optional decoded EDID entry on Windows.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "nsh", derive(JsObject))]
pub struct WindowsMonitorDetails {
    /// GDI display device name (`"\\\\.\\DISPLAY1"`).
    pub device_name: String,
    /// Effective horizontal DPI from `GetDpiForMonitor`.
    pub dpi: Option<u32>,
    /// Logical desktop origin X coordinate.
    pub position_x: i32,
    /// Logical desktop origin Y coordinate.
    pub position_y: i32,
    /// Whether this is the primary monitor.
    pub primary: bool,
    /// Decoded monitor EDID, if found in the Windows display registry.
    pub edid: Option<EdidInfo>,
}

#[cfg(windows)]
pub(crate) mod win32_deep {
    use std::collections::BTreeSet;
    use std::ffi::c_void;
    use std::net::{Ipv4Addr, Ipv6Addr};
    use std::thread;
    use std::time::Duration;

    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        DIGCF_ALLCLASSES, DIGCF_PRESENT, HDEVINFO, SP_DEVINFO_DATA, SPDRP_CLASS, SPDRP_DEVICEDESC,
        SPDRP_FRIENDLYNAME, SPDRP_HARDWAREID, SPDRP_MFG, SPDRP_SERVICE, SetupDiDestroyDeviceInfoList,
        SetupDiEnumDeviceInfo, SetupDiGetClassDevsW, SetupDiGetDeviceRegistryPropertyW,
    };
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_BUFFER_OVERFLOW, ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS, FILETIME, FreeLibrary,
        INVALID_HANDLE_VALUE, LPARAM, LUID, RECT,
    };
    use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;
    use windows_sys::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
    };
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_INCLUDE_PREFIX, GetAdaptersAddresses, GetIfEntry2,
        IP_ADAPTER_ADDRESSES_LH, MIB_IF_ROW2,
    };
    use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows_sys::Win32::Networking::WinSock::{
        AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR, SOCKADDR_IN, SOCKADDR_IN6,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;
    use windows_sys::Win32::System::Ioctl::{
        DEVICE_SEEK_PENALTY_DESCRIPTOR, DISK_PERFORMANCE, IOCTL_DISK_PERFORMANCE,
        IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery, STORAGE_DEVICE_DESCRIPTOR,
        STORAGE_PROPERTY_QUERY, StorageDeviceProperty, StorageDeviceSeekPenaltyProperty,
    };
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows_sys::Win32::System::ProcessStatus::{
        ENUM_PAGE_FILE_INFORMATION, K32EnumPageFilesW, K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_BINARY, REG_DWORD, REG_VALUE_TYPE, RegCloseKey,
        RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW,
    };
    use windows_sys::Win32::System::SystemInformation::{
        CacheData, CacheInstruction, CacheUnified, FIRMWARE_TYPE, FirmwareTypeUefi, GetFirmwareType,
        GetLogicalProcessorInformationEx, RelationCache, RelationNumaNode, RelationProcessorCore,
        SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetSystemTimes};
    use windows_sys::Win32::System::Time::{DYNAMIC_TIME_ZONE_INFORMATION, GetDynamicTimeZoneInformation};
    use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows_sys::core::{BOOL, GUID, HRESULT};

    use super::{
        WindowsCpuTopology, WindowsDxgiAdapter, WindowsMonitorDetails, WindowsPagefileUsage,
        WindowsPhysicalDisk,
    };
    use crate::common::{
        AcceleratorInfo, NetworkConfigInfo, NetworkInterfaceInfo, NetworkInterfaceKind, PciDeviceSummary,
        PeripheralDeviceInfo, PeripheralsInfo, RuntimeEnvironmentInfo, SecurityInfo, UsbDeviceSummary,
        pci_vendor_name,
    };
    use crate::edid::{EdidInfo, parse_edid};
    use crate::ext::windows::parse_pnp_pci_ids;

    fn to_wide_null(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn from_wide_nul(buf: &[u16]) -> String {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len]).trim().to_owned()
    }

    fn reg_read_u32(subkey: &str, value_name: &str) -> Option<u32> {
        let wsub = to_wide_null(subkey);
        let wval = to_wide_null(value_name);
        let mut hkey: HKEY = std::ptr::null_mut();
        // SAFETY: Opening HKLM subkey read-only.
        if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, wsub.as_ptr(), 0, KEY_READ, &mut hkey) }
            != ERROR_SUCCESS
        {
            return None;
        }
        let mut val_type: REG_VALUE_TYPE = 0;
        let mut data: u32 = 0;
        let mut size = std::mem::size_of::<u32>() as u32;
        // SAFETY: Querying a 4-byte REG_DWORD into `data`.
        let rc = unsafe {
            RegQueryValueExW(
                hkey,
                wval.as_ptr(),
                std::ptr::null_mut(),
                &mut val_type,
                (&mut data as *mut u32).cast(),
                &mut size,
            )
        };
        unsafe { RegCloseKey(hkey) };
        (rc == ERROR_SUCCESS && val_type == REG_DWORD).then_some(data)
    }

    fn sockaddr_to_ip(sa: *const SOCKADDR) -> Option<(bool, String)> {
        if sa.is_null() {
            return None;
        }
        // SAFETY: `sa` points to a valid `SOCKADDR` from `GetAdaptersAddresses`.
        let family = unsafe { (*sa).sa_family };
        if family == AF_INET {
            let sin = unsafe { std::ptr::read_unaligned(sa.cast::<SOCKADDR_IN>()) };
            let addr = unsafe { sin.sin_addr.S_un.S_addr };
            Some((false, Ipv4Addr::from(u32::from_be(addr)).to_string()))
        } else if family == AF_INET6 {
            let sin6 = unsafe { std::ptr::read_unaligned(sa.cast::<SOCKADDR_IN6>()) };
            let bytes = unsafe { sin6.sin6_addr.u.Byte };
            Some((true, Ipv6Addr::from(bytes).to_string()))
        } else {
            None
        }
    }

    /// Queries all Windows network interfaces, traffic/error counters, default gateways, and DNS servers.
    pub(crate) fn query_network_and_config() -> (Vec<NetworkInterfaceInfo>, NetworkConfigInfo) {
        let flags = GAA_FLAG_INCLUDE_PREFIX | GAA_FLAG_INCLUDE_GATEWAYS;
        let mut buf_len: u32 = 16 * 1024;
        let mut buf: Vec<u8> = vec![0u8; buf_len as usize];

        for _ in 0..3 {
            // SAFETY: `buf` has `buf_len` writable bytes for `GetAdaptersAddresses`.
            let rc = unsafe {
                GetAdaptersAddresses(
                    AF_UNSPEC as u32,
                    flags,
                    std::ptr::null_mut(),
                    buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>(),
                    &mut buf_len,
                )
            };
            if rc == ERROR_SUCCESS {
                break;
            }
            if rc == ERROR_BUFFER_OVERFLOW && buf_len > 0 && buf_len <= 16 * 1024 * 1024 {
                buf.resize(buf_len as usize, 0);
            } else {
                return (Vec::new(), NetworkConfigInfo::default());
            }
        }

        let mut interfaces = Vec::new();
        let mut primary_interface = None;
        let mut default_gateways = Vec::new();
        let mut dns_servers = Vec::new();
        let mut search_domains = Vec::new();
        let mut seen_gw = BTreeSet::new();
        let mut seen_dns = BTreeSet::new();

        let mut cur = buf.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        while !cur.is_null() {
            // SAFETY: `cur` walks the linked list allocated inside `buf`.
            let ad = unsafe { &*cur };
            let name = if !ad.FriendlyName.is_null() {
                let mut len = 0usize;
                while unsafe { *ad.FriendlyName.add(len) } != 0 && len < 512 {
                    len += 1;
                }
                String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(ad.FriendlyName, len) })
            } else {
                format!("if{}", ad.Ipv6IfIndex)
            };

            let driver = if !ad.Description.is_null() {
                let mut len = 0usize;
                while unsafe { *ad.Description.add(len) } != 0 && len < 512 {
                    len += 1;
                }
                let s = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(ad.Description, len) });
                (!s.is_empty()).then_some(s)
            } else {
                None
            };

            // Standard IANA ifType codes returned by `IP_ADAPTER_ADDRESSES_LH.IfType`.
            let kind = match ad.IfType {
                24 => NetworkInterfaceKind::Loopback,
                71 => NetworkInterfaceKind::Wifi,
                6 => NetworkInterfaceKind::Ethernet,
                131 => NetworkInterfaceKind::Vpn,
                243 | 244 => NetworkInterfaceKind::Cellular,
                _ => NetworkInterfaceKind::Other,
            };

            let mac = if ad.PhysicalAddressLength == 6 {
                let bytes = &ad.PhysicalAddress[..6];
                let formatted = bytes
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<Vec<_>>()
                    .join(":");
                (formatted != "00:00:00:00:00:00").then_some(formatted)
            } else {
                None
            };

            let mut ipv4 = Vec::new();
            let mut ipv6 = Vec::new();
            let mut ua = ad.FirstUnicastAddress;
            while !ua.is_null() {
                let rec = unsafe { &*ua };
                if let Some((is_v6, ip)) = sockaddr_to_ip(rec.Address.lpSockaddr) {
                    if is_v6 {
                        if !ipv6.contains(&ip) {
                            ipv6.push(ip);
                        }
                    } else if !ipv4.contains(&ip) {
                        ipv4.push(ip);
                    }
                }
                ua = rec.Next;
            }

            let is_up = ad.OperStatus == IfOperStatusUp;
            let mut gw = ad.FirstGatewayAddress;
            while !gw.is_null() {
                let rec = unsafe { &*gw };
                if let Some((_, ip)) = sockaddr_to_ip(rec.Address.lpSockaddr) {
                    if is_up && primary_interface.is_none() {
                        primary_interface = Some(name.clone());
                    }
                    if seen_gw.insert(ip.clone()) {
                        default_gateways.push(ip);
                    }
                }
                gw = rec.Next;
            }

            if is_up {
                let mut dns = ad.FirstDnsServerAddress;
                while !dns.is_null() {
                    let rec = unsafe { &*dns };
                    if let Some((_, ip)) = sockaddr_to_ip(rec.Address.lpSockaddr)
                        && !ip.starts_with("fec0:0:0:ffff::")
                        && seen_dns.insert(ip.clone())
                    {
                        dns_servers.push(ip);
                    }
                    dns = rec.Next;
                }
                if !ad.DnsSuffix.is_null() {
                    let mut len = 0usize;
                    while unsafe { *ad.DnsSuffix.add(len) } != 0 && len < 256 {
                        len += 1;
                    }
                    let suffix =
                        String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(ad.DnsSuffix, len) });
                    if !suffix.is_empty() && !search_domains.contains(&suffix) {
                        search_domains.push(suffix);
                    }
                }
            }

            let mut row = MIB_IF_ROW2 {
                InterfaceLuid: ad.Luid,
                ..Default::default()
            };
            // SAFETY: `InterfaceLuid` identifies the interface for `GetIfEntry2`.
            let has_stats = unsafe { GetIfEntry2(&mut row) } == ERROR_SUCCESS;
            let speed_bps = ad.TransmitLinkSpeed.max(ad.ReceiveLinkSpeed);
            let speed_mbps = (speed_bps > 0 && speed_bps != u64::MAX).then_some(speed_bps / 1_000_000);

            interfaces.push(NetworkInterfaceInfo {
                name,
                kind,
                mac,
                ipv4,
                ipv6,
                mtu: (ad.Mtu > 0 && ad.Mtu != u32::MAX).then_some(ad.Mtu),
                speed_mbps,
                is_up,
                is_running: is_up,
                rx_bytes: if has_stats { row.InOctets } else { 0 },
                tx_bytes: if has_stats { row.OutOctets } else { 0 },
                rx_packets: if has_stats {
                    row.InUcastPkts.saturating_add(row.InNUcastPkts)
                } else {
                    0
                },
                tx_packets: if has_stats {
                    row.OutUcastPkts.saturating_add(row.OutNUcastPkts)
                } else {
                    0
                },
                rx_errors: if has_stats { row.InErrors } else { 0 },
                tx_errors: if has_stats { row.OutErrors } else { 0 },
                rx_dropped: if has_stats { row.InDiscards } else { 0 },
                tx_dropped: if has_stats { row.OutDiscards } else { 0 },
                driver,
            });

            cur = ad.Next;
        }

        (
            interfaces,
            NetworkConfigInfo {
                primary_interface,
                default_gateways,
                dns_servers,
                search_domains,
                wifi_links: Vec::new(),
            },
        )
    }

    /// Queries Windows CPU physical cores, cache sizes, NUMA nodes, ISA features, and sampled usage.
    pub(crate) fn query_cpu_topology() -> WindowsCpuTopology {
        let mut len: u32 = 0;
        // SAFETY: First call queries required buffer size.
        unsafe { GetLogicalProcessorInformationEx(0xFFFF, std::ptr::null_mut(), &mut len) };
        let mut physical_cores = 0u32;
        let mut numa_nodes = 0u32;
        let mut l1i = None;
        let mut l1d = None;
        let mut l2 = None;
        let mut l3 = None;
        let mut eff_classes = BTreeSet::new();

        if len > 0 && len <= 4 * 1024 * 1024 {
            let mut buf = vec![0u8; len as usize];
            // SAFETY: `buf` has `len` writable bytes for `SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX` records.
            if unsafe {
                GetLogicalProcessorInformationEx(
                    0xFFFF,
                    buf.as_mut_ptr().cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>(),
                    &mut len,
                )
            } != 0
            {
                let mut offset = 0usize;
                let total = (len as usize).min(buf.len());
                while offset + std::mem::size_of::<u32>() * 2 <= total {
                    let ptr =
                        unsafe { buf.as_ptr().add(offset) }.cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>();
                    let rec = unsafe { &*ptr };
                    let rec_size = rec.Size as usize;
                    if rec_size == 0 || offset + rec_size > total {
                        break;
                    }
                    #[allow(non_upper_case_globals)]
                    match rec.Relationship {
                        RelationProcessorCore => {
                            physical_cores += 1;
                            let eff = unsafe { rec.Anonymous.Processor.EfficiencyClass };
                            eff_classes.insert(eff);
                        },
                        RelationNumaNode => {
                            numa_nodes += 1;
                        },
                        RelationCache => {
                            let cache = unsafe { rec.Anonymous.Cache };
                            let size = u64::from(cache.CacheSize);
                            if size > 0 {
                                match (cache.Level, cache.Type) {
                                    (1, CacheInstruction) => {
                                        l1i = Some(l1i.map_or(size, |v: u64| v.max(size)));
                                    },
                                    (1, CacheData) => {
                                        l1d = Some(l1d.map_or(size, |v: u64| v.max(size)));
                                    },
                                    (2, CacheUnified | CacheData) => {
                                        l2 = Some(l2.map_or(size, |v: u64| v.max(size)));
                                    },
                                    (3, CacheUnified | CacheData) => {
                                        l3 = Some(l3.map_or(size, |v: u64| v.max(size)));
                                    },
                                    _ => {},
                                }
                            }
                        },
                        _ => {},
                    }
                    offset += rec_size;
                }
            }
        }

        WindowsCpuTopology {
            physical_cores: (physical_cores > 0).then_some(physical_cores),
            numa_nodes: (numa_nodes > 0).then_some(numa_nodes),
            l1i_cache_bytes: l1i,
            l1d_cache_bytes: l1d,
            l2_cache_bytes: l2,
            l3_cache_bytes: l3,
            efficiency_classes: (!eff_classes.is_empty()).then_some(eff_classes.len() as u32),
            features: detect_cpu_features(),
            usage_percent: sample_windows_cpu_usage(),
        }
    }

    fn detect_cpu_features() -> Vec<String> {
        let mut features = Vec::new();
        #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
        {
            for (name, supported) in [
                ("sse", std::is_x86_feature_detected!("sse")),
                ("sse2", std::is_x86_feature_detected!("sse2")),
                ("sse3", std::is_x86_feature_detected!("sse3")),
                ("ssse3", std::is_x86_feature_detected!("ssse3")),
                ("sse4.1", std::is_x86_feature_detected!("sse4.1")),
                ("sse4.2", std::is_x86_feature_detected!("sse4.2")),
                ("aes", std::is_x86_feature_detected!("aes")),
                ("sha", std::is_x86_feature_detected!("sha")),
                ("avx", std::is_x86_feature_detected!("avx")),
                ("avx2", std::is_x86_feature_detected!("avx2")),
                ("fma", std::is_x86_feature_detected!("fma")),
                ("bmi1", std::is_x86_feature_detected!("bmi1")),
                ("bmi2", std::is_x86_feature_detected!("bmi2")),
                ("f16c", std::is_x86_feature_detected!("f16c")),
                ("avx512f", std::is_x86_feature_detected!("avx512f")),
                ("avx512vnni", std::is_x86_feature_detected!("avx512vnni")),
            ] {
                if supported {
                    features.push(name.to_owned());
                }
            }
        }
        #[cfg(target_arch = "aarch64")]
        {
            features.push("neon".to_owned());
        }
        features.sort();
        features
    }

    fn filetime_to_u64(ft: FILETIME) -> u64 {
        (u64::from(ft.dwHighDateTime) << 32) | u64::from(ft.dwLowDateTime)
    }

    fn sample_windows_cpu_usage() -> Option<f64> {
        let mut idle1 = FILETIME::default();
        let mut kern1 = FILETIME::default();
        let mut user1 = FILETIME::default();
        if unsafe { GetSystemTimes(&mut idle1, &mut kern1, &mut user1) } == 0 {
            return None;
        }
        thread::sleep(Duration::from_millis(40));
        let mut idle2 = FILETIME::default();
        let mut kern2 = FILETIME::default();
        let mut user2 = FILETIME::default();
        if unsafe { GetSystemTimes(&mut idle2, &mut kern2, &mut user2) } == 0 {
            return None;
        }
        let d_idle = filetime_to_u64(idle2).saturating_sub(filetime_to_u64(idle1));
        let d_kern = filetime_to_u64(kern2).saturating_sub(filetime_to_u64(kern1));
        let d_user = filetime_to_u64(user2).saturating_sub(filetime_to_u64(user1));
        // On Windows, `kern` includes `idle`.
        let total = d_kern.saturating_add(d_user);
        if total == 0 {
            return None;
        }
        let busy = total.saturating_sub(d_idle);
        Some((busy as f64 / total as f64 * 100.0).clamp(0.0, 100.0))
    }

    /// Queries DXGI adapters (`IDXGIFactory1::EnumAdapters1`) via dynamic `dxgi.dll` load for accurate 64-bit VRAM.
    pub(crate) fn query_dxgi_adapters() -> Vec<WindowsDxgiAdapter> {
        const DXGI_ADAPTER_FLAG_SOFTWARE: u32 = 2;
        // IID_IDXGIFactory1 = {770aae78-f26f-4dba-a829-253c83d1b387}
        const IID_IDXGI_FACTORY1: GUID = GUID {
            data1: 0x770a_ae78,
            data2: 0xf26f,
            data3: 0x4dba,
            data4: [0xa8, 0x29, 0x25, 0x3c, 0x83, 0xd1, 0xb3, 0x87],
        };

        #[repr(C)]
        struct DxgiAdapterDesc1 {
            description: [u16; 128],
            vendor_id: u32,
            device_id: u32,
            sub_sys_id: u32,
            revision: u32,
            dedicated_video_memory: usize,
            dedicated_system_memory: usize,
            shared_system_memory: usize,
            adapter_luid: LUID,
            flags: u32,
        }

        #[repr(C)]
        struct IUnknownVtbl {
            query_interface: usize,
            add_ref: usize,
            release: unsafe extern "system" fn(*mut c_void) -> u32,
        }

        #[repr(C)]
        struct IDXGIFactory1Vtbl {
            base: IUnknownVtbl,
            set_private_data: usize,
            set_private_data_interface: usize,
            get_private_data: usize,
            get_parent: usize,
            enum_adapters: usize,
            make_window_association: usize,
            get_window_association: usize,
            create_swap_chain: usize,
            create_software_adapter: usize,
            enum_adapters1: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> HRESULT,
        }

        #[repr(C)]
        struct IDXGIAdapter1Vtbl {
            base: IUnknownVtbl,
            set_private_data: usize,
            set_private_data_interface: usize,
            get_private_data: usize,
            get_parent: usize,
            enum_outputs: usize,
            get_desc: usize,
            check_interface_support: usize,
            get_desc1: unsafe extern "system" fn(*mut c_void, *mut DxgiAdapterDesc1) -> HRESULT,
        }

        let wdll = to_wide_null("dxgi.dll");
        let hmod = unsafe { LoadLibraryW(wdll.as_ptr()) };
        if hmod.is_null() {
            return Vec::new();
        }
        let Some(proc_fn) = (unsafe { GetProcAddress(hmod, c"CreateDXGIFactory1".as_ptr().cast()) }) else {
            unsafe { FreeLibrary(hmod) };
            return Vec::new();
        };
        let create_factory1: unsafe extern "system" fn(*const GUID, *mut *mut c_void) -> HRESULT =
            unsafe { std::mem::transmute(proc_fn) };

        let mut factory: *mut c_void = std::ptr::null_mut();
        let hr = unsafe { create_factory1(&IID_IDXGI_FACTORY1, &mut factory) };
        if hr < 0 || factory.is_null() {
            unsafe { FreeLibrary(hmod) };
            return Vec::new();
        }

        let mut adapters = Vec::new();
        let factory_vtbl = unsafe { &*(*(factory.cast::<*const IDXGIFactory1Vtbl>())) };
        for idx in 0..32u32 {
            let mut adapter: *mut c_void = std::ptr::null_mut();
            let hr_enum = unsafe { (factory_vtbl.enum_adapters1)(factory, idx, &mut adapter) };
            if hr_enum < 0 || adapter.is_null() {
                break;
            }
            let adapter_vtbl = unsafe { &*(*(adapter.cast::<*const IDXGIAdapter1Vtbl>())) };
            let mut desc: DxgiAdapterDesc1 = unsafe { std::mem::zeroed() };
            if unsafe { (adapter_vtbl.get_desc1)(adapter, &mut desc) } >= 0 {
                let name = from_wide_nul(&desc.description);
                adapters.push(WindowsDxgiAdapter {
                    name,
                    vendor_id: desc.vendor_id,
                    device_id: desc.device_id,
                    dedicated_vram_bytes: desc.dedicated_video_memory as u64,
                    shared_system_memory_bytes: desc.shared_system_memory as u64,
                    is_software: (desc.flags & DXGI_ADAPTER_FLAG_SOFTWARE) != 0,
                });
            }
            unsafe { (adapter_vtbl.base.release)(adapter) };
        }
        unsafe { (factory_vtbl.base.release)(factory) };
        unsafe { FreeLibrary(hmod) };
        adapters
    }

    fn bus_type_name(code: i32) -> &'static str {
        match code {
            1 => "scsi",
            2 => "atapi",
            3 => "ata",
            4 => "1394",
            5 => "ssa",
            6 => "fibre",
            7 => "usb",
            8 => "raid",
            9 => "iscsi",
            10 => "sas",
            11 => "sata",
            12 => "sd",
            13 => "mmc",
            14 => "virtual",
            15 => "file-backed-virtual",
            16 => "spaces",
            17 => "nvme",
            18 => "scm",
            19 => "ufs",
            _ => "unknown",
        }
    }

    fn read_cstr_at(buf: &[u8], offset: u32) -> Option<String> {
        let start = offset as usize;
        if start == 0 || start >= buf.len() {
            return None;
        }
        let end = buf[start..]
            .iter()
            .position(|&b| b == 0)
            .map(|p| start + p)
            .unwrap_or(buf.len());
        let text = String::from_utf8_lossy(&buf[start..end]).trim().to_owned();
        (!text.is_empty()).then_some(text)
    }

    /// Probes `\\\\.\\PhysicalDrive0..15` using `IOCTL_STORAGE_QUERY_PROPERTY` and `IOCTL_DISK_PERFORMANCE`.
    pub(crate) fn query_physical_disks() -> Vec<WindowsPhysicalDisk> {
        let mut out = Vec::new();
        for idx in 0..16u32 {
            let path = format!("\\\\.\\PhysicalDrive{idx}");
            let wpath = to_wide_null(&path);
            // Opening with `dwDesiredAccess = 0` queries storage metadata without requiring admin rights.
            let handle = unsafe {
                CreateFileW(
                    wpath.as_ptr(),
                    0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    0,
                    std::ptr::null_mut(),
                )
            };
            if handle == INVALID_HANDLE_VALUE || handle.is_null() {
                continue;
            }

            let mut dev_query = STORAGE_PROPERTY_QUERY {
                PropertyId: StorageDeviceProperty,
                QueryType: PropertyStandardQuery,
                AdditionalParameters: [0],
            };
            let mut dev_buf = vec![0u8; 4096];
            let mut returned: u32 = 0;
            let has_dev = unsafe {
                DeviceIoControl(
                    handle,
                    IOCTL_STORAGE_QUERY_PROPERTY,
                    (&mut dev_query as *mut STORAGE_PROPERTY_QUERY).cast(),
                    std::mem::size_of::<STORAGE_PROPERTY_QUERY>() as u32,
                    dev_buf.as_mut_ptr().cast(),
                    dev_buf.len() as u32,
                    &mut returned,
                    std::ptr::null_mut(),
                )
            } != 0
                && (returned as usize) >= std::mem::size_of::<STORAGE_DEVICE_DESCRIPTOR>();

            let (model, serial, firmware, bus_type, removable) = if has_dev {
                let desc =
                    unsafe { std::ptr::read_unaligned(dev_buf.as_ptr().cast::<STORAGE_DEVICE_DESCRIPTOR>()) };
                let vendor = read_cstr_at(&dev_buf[..returned as usize], desc.VendorIdOffset);
                let product = read_cstr_at(&dev_buf[..returned as usize], desc.ProductIdOffset);
                let model = match (vendor, product) {
                    (Some(v), Some(p)) if !p.to_ascii_lowercase().starts_with(&v.to_ascii_lowercase()) => {
                        Some(format!("{v} {p}"))
                    },
                    (_, Some(p)) => Some(p),
                    (Some(v), None) => Some(v),
                    (None, None) => None,
                };
                let serial = read_cstr_at(&dev_buf[..returned as usize], desc.SerialNumberOffset);
                let firmware = read_cstr_at(&dev_buf[..returned as usize], desc.ProductRevisionOffset);
                let bus = bus_type_name(desc.BusType);
                let bus_type = (bus != "unknown").then(|| bus.to_owned());
                (model, serial, firmware, bus_type, desc.RemovableMedia)
            } else {
                (None, None, None, None, false)
            };

            let mut seek_query = STORAGE_PROPERTY_QUERY {
                PropertyId: StorageDeviceSeekPenaltyProperty,
                QueryType: PropertyStandardQuery,
                AdditionalParameters: [0],
            };
            let mut seek_desc = DEVICE_SEEK_PENALTY_DESCRIPTOR::default();
            let mut seek_ret: u32 = 0;
            let is_ssd = if unsafe {
                DeviceIoControl(
                    handle,
                    IOCTL_STORAGE_QUERY_PROPERTY,
                    (&mut seek_query as *mut STORAGE_PROPERTY_QUERY).cast(),
                    std::mem::size_of::<STORAGE_PROPERTY_QUERY>() as u32,
                    (&mut seek_desc as *mut DEVICE_SEEK_PENALTY_DESCRIPTOR).cast(),
                    std::mem::size_of::<DEVICE_SEEK_PENALTY_DESCRIPTOR>() as u32,
                    &mut seek_ret,
                    std::ptr::null_mut(),
                )
            } != 0
            {
                Some(!seek_desc.IncursSeekPenalty)
            } else {
                None
            };

            let mut perf = DISK_PERFORMANCE::default();
            let mut perf_ret: u32 = 0;
            let has_perf = unsafe {
                DeviceIoControl(
                    handle,
                    IOCTL_DISK_PERFORMANCE,
                    std::ptr::null(),
                    0,
                    (&mut perf as *mut DISK_PERFORMANCE).cast(),
                    std::mem::size_of::<DISK_PERFORMANCE>() as u32,
                    &mut perf_ret,
                    std::ptr::null_mut(),
                )
            } != 0;

            unsafe { CloseHandle(handle) };

            out.push(WindowsPhysicalDisk {
                device_path: path,
                model,
                serial,
                firmware,
                bus_type,
                is_ssd,
                removable,
                reads_completed: has_perf.then_some(u64::from(perf.ReadCount)),
                writes_completed: has_perf.then_some(u64::from(perf.WriteCount)),
                read_bytes: has_perf.then(|| u64::try_from(perf.BytesRead).unwrap_or(0)),
                write_bytes: has_perf.then(|| u64::try_from(perf.BytesWritten).unwrap_or(0)),
            });
        }
        out
    }

    /// Queries actual pagefile allocation and usage via `K32EnumPageFilesW`.
    pub(crate) fn query_pagefile_usage(page_size: u64) -> Option<WindowsPagefileUsage> {
        struct Acc {
            page_size: u64,
            total: u64,
            used: u64,
            peak: u64,
            seen: bool,
        }

        unsafe extern "system" fn on_pagefile(
            ctx: *mut c_void,
            info: *mut ENUM_PAGE_FILE_INFORMATION,
            _filename: windows_sys::core::PCWSTR,
        ) -> BOOL {
            if ctx.is_null() || info.is_null() {
                return 1;
            }
            let acc = unsafe { &mut *ctx.cast::<Acc>() };
            let rec = unsafe { &*info };
            acc.seen = true;
            acc.total = acc
                .total
                .saturating_add((rec.TotalSize as u64).saturating_mul(acc.page_size));
            acc.used = acc
                .used
                .saturating_add((rec.TotalInUse as u64).saturating_mul(acc.page_size));
            acc.peak = acc
                .peak
                .saturating_add((rec.PeakUsage as u64).saturating_mul(acc.page_size));
            1
        }

        let mut acc = Acc {
            page_size: page_size.max(4096),
            total: 0,
            used: 0,
            peak: 0,
            seen: false,
        };
        // SAFETY: `acc` lives for the entire synchronous `K32EnumPageFilesW` enumeration.
        let ok = unsafe { K32EnumPageFilesW(Some(on_pagefile), (&mut acc as *mut Acc).cast()) };
        (ok != 0 && acc.seen).then_some(WindowsPagefileUsage {
            total_bytes: acc.total,
            used_bytes: acc.used,
            peak_bytes: acc.peak,
        })
    }

    fn setupdi_prop_string(dev_info: HDEVINFO, dev_data: &mut SP_DEVINFO_DATA, prop: u32) -> Option<String> {
        let mut req_size: u32 = 0;
        let mut reg_type: u32 = 0;
        unsafe {
            SetupDiGetDeviceRegistryPropertyW(
                dev_info,
                dev_data,
                prop,
                &mut reg_type,
                std::ptr::null_mut(),
                0,
                &mut req_size,
            );
        }
        if req_size == 0 || req_size > 16 * 1024 {
            return None;
        }
        let mut buf = vec![0u16; (req_size as usize).div_ceil(2)];
        let ok = unsafe {
            SetupDiGetDeviceRegistryPropertyW(
                dev_info,
                dev_data,
                prop,
                &mut reg_type,
                buf.as_mut_ptr().cast(),
                (buf.len() * 2) as u32,
                &mut req_size,
            )
        };
        if ok == 0 {
            return None;
        }
        let s = from_wide_nul(&buf);
        (!s.is_empty()).then_some(s)
    }

    /// Enumerates Windows PCI, USB, Input, Audio, Bluetooth, Camera, and ComputeAccelerator (NPU) devices.
    pub(crate) fn query_setupdi_peripherals_and_accelerators() -> (PeripheralsInfo, Vec<AcceleratorInfo>, bool)
    {
        let mut peripherals = PeripheralsInfo::default();
        let mut accelerators = Vec::new();
        let mut has_security_tpm = false;

        let hdev = unsafe {
            SetupDiGetClassDevsW(
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null_mut(),
                DIGCF_PRESENT | DIGCF_ALLCLASSES,
            )
        };
        if hdev == INVALID_HANDLE_VALUE as isize || hdev == 0 {
            return (peripherals, accelerators, false);
        }

        let mut seen_pci = BTreeSet::new();
        let mut seen_usb = BTreeSet::new();

        let mut idx = 0u32;
        loop {
            let mut dev_data = SP_DEVINFO_DATA {
                cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
                ..Default::default()
            };
            if unsafe { SetupDiEnumDeviceInfo(hdev, idx, &mut dev_data) } == 0 {
                break;
            }
            idx += 1;
            if idx > 4096 {
                break;
            }

            let class_name = setupdi_prop_string(hdev, &mut dev_data, SPDRP_CLASS).unwrap_or_default();
            let class_lower = class_name.to_ascii_lowercase();
            let desc = setupdi_prop_string(hdev, &mut dev_data, SPDRP_FRIENDLYNAME)
                .or_else(|| setupdi_prop_string(hdev, &mut dev_data, SPDRP_DEVICEDESC));
            let hwid = setupdi_prop_string(hdev, &mut dev_data, SPDRP_HARDWAREID).unwrap_or_default();
            let hwid_upper = hwid.to_ascii_uppercase();
            let driver = setupdi_prop_string(hdev, &mut dev_data, SPDRP_SERVICE);
            let mfg = setupdi_prop_string(hdev, &mut dev_data, SPDRP_MFG);

            if class_lower == "securitydevices"
                && desc
                    .as_deref()
                    .is_some_and(|d| d.to_ascii_lowercase().contains("trusted platform module"))
            {
                has_security_tpm = true;
            }

            if hwid_upper.starts_with("PCI\\") {
                let (ven, dev) = parse_pnp_pci_ids(&hwid_upper);
                if let (Some(v), Some(d)) = (ven, dev) {
                    let key = (v, d, desc.clone().unwrap_or_default());
                    if seen_pci.insert(key) {
                        peripherals.pci.push(PciDeviceSummary {
                            address: format!("PCI\\VEN_{v:04X}&DEV_{d:04X}"),
                            vendor_id: v,
                            device_id: d,
                            class_code: 0,
                            driver: driver.clone(),
                            description: desc.clone(),
                        });
                    }
                }
            } else if hwid_upper.starts_with("USB\\") {
                let parse_hex4 = |marker: &str| -> Option<u16> {
                    let pos = hwid_upper.find(marker)? + marker.len();
                    u16::from_str_radix(hwid_upper.get(pos..pos + 4)?, 16).ok()
                };
                if let (Some(vid), Some(pid)) = (parse_hex4("VID_"), parse_hex4("PID_"))
                    && seen_usb.insert((vid, pid))
                {
                    peripherals.usb.push(UsbDeviceSummary {
                        bus: 0,
                        device: 0,
                        vendor_id: vid,
                        product_id: pid,
                        manufacturer: mfg.clone(),
                        product: desc.clone(),
                        speed: None,
                        device_class: 0,
                    });
                }
            }

            let Some(name) = desc else {
                continue;
            };
            match class_lower.as_str() {
                "keyboard" | "mouse" | "hidclass" => {
                    if peripherals.input.len() < 64 && !peripherals.input.iter().any(|p| p.name == name) {
                        peripherals.input.push(PeripheralDeviceInfo {
                            name,
                            category: "input".to_owned(),
                            bus: Some(class_name),
                            path: (!hwid.is_empty()).then_some(hwid),
                        });
                    }
                },
                "media" | "audioendpoint" => {
                    if peripherals.audio.len() < 64 && !peripherals.audio.iter().any(|p| p.name == name) {
                        peripherals.audio.push(PeripheralDeviceInfo {
                            name,
                            category: "audio".to_owned(),
                            bus: Some(class_name),
                            path: (!hwid.is_empty()).then_some(hwid),
                        });
                    }
                },
                "bluetooth" => {
                    if peripherals.bluetooth.len() < 32
                        && !peripherals.bluetooth.iter().any(|p| p.name == name)
                    {
                        peripherals.bluetooth.push(PeripheralDeviceInfo {
                            name,
                            category: "bluetooth".to_owned(),
                            bus: Some("bluetooth".to_owned()),
                            path: (!hwid.is_empty()).then_some(hwid),
                        });
                    }
                },
                "camera" | "image" => {
                    if peripherals.cameras.len() < 32 && !peripherals.cameras.iter().any(|p| p.name == name) {
                        peripherals.cameras.push(PeripheralDeviceInfo {
                            name,
                            category: "camera".to_owned(),
                            bus: Some(class_name),
                            path: (!hwid.is_empty()).then_some(hwid),
                        });
                    }
                },
                "computeaccelerator" => {
                    let (ven, _) = parse_pnp_pci_ids(&hwid_upper);
                    accelerators.push(AcceleratorInfo {
                        name,
                        kind: "npu".to_owned(),
                        vendor: ven.and_then(pci_vendor_name).map(str::to_owned).or(mfg),
                        driver,
                        device_path: (!hwid.is_empty()).then_some(hwid),
                        unified_memory: Some(true),
                        compute_backends: vec!["directml".to_owned()],
                        memory_bytes: None,
                    });
                },
                _ => {},
            }
        }

        unsafe { SetupDiDestroyDeviceInfoList(hdev) };
        (peripherals, accelerators, has_security_tpm)
    }

    /// Queries Windows monitors for DPI, desktop coordinates, and Registry EDID metadata.
    pub(crate) fn query_monitor_details() -> Vec<WindowsMonitorDetails> {
        unsafe extern "system" fn enum_proc(
            hmon: HMONITOR,
            _hdc: HDC,
            _rect: *mut RECT,
            lparam: LPARAM,
        ) -> BOOL {
            if lparam == 0 {
                return 1;
            }
            let out = unsafe { &mut *(lparam as *mut Vec<WindowsMonitorDetails>) };
            let mut mi = MONITORINFOEXW::default();
            mi.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
            if unsafe { GetMonitorInfoW(hmon, (&mut mi as *mut MONITORINFOEXW).cast()) } == 0 {
                return 1;
            }
            let mut dpi_x: u32 = 0;
            let mut dpi_y: u32 = 0;
            let dpi = if unsafe { GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) } >= 0
                && dpi_x > 0
            {
                Some(dpi_x)
            } else {
                None
            };
            out.push(WindowsMonitorDetails {
                device_name: from_wide_nul(&mi.szDevice),
                dpi,
                position_x: mi.monitorInfo.rcMonitor.left,
                position_y: mi.monitorInfo.rcMonitor.top,
                primary: (mi.monitorInfo.dwFlags & 1) != 0,
                edid: None,
            });
            1
        }

        let mut monitors: Vec<WindowsMonitorDetails> = Vec::new();
        // SAFETY: `monitors` stays valid during synchronous `EnumDisplayMonitors`.
        unsafe {
            EnumDisplayMonitors(
                std::ptr::null_mut(),
                std::ptr::null(),
                Some(enum_proc),
                (&mut monitors as *mut Vec<WindowsMonitorDetails>) as LPARAM,
            );
        }

        let edids = query_registry_edids();
        for (mon, edid) in monitors.iter_mut().zip(edids) {
            mon.edid = Some(edid);
        }
        monitors
    }

    fn enum_subkeys(parent: HKEY) -> Vec<String> {
        let mut names = Vec::new();
        let mut idx = 0u32;
        loop {
            let mut buf = [0u16; 256];
            let mut len = buf.len() as u32;
            let rc = unsafe {
                RegEnumKeyExW(
                    parent,
                    idx,
                    buf.as_mut_ptr(),
                    &mut len,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            if rc != ERROR_SUCCESS {
                break;
            }
            names.push(String::from_utf16_lossy(&buf[..len as usize]));
            idx += 1;
            if idx > 128 {
                break;
            }
        }
        names
    }

    fn query_registry_edids() -> Vec<EdidInfo> {
        let mut out = Vec::new();
        let root_path = to_wide_null(r"SYSTEM\CurrentControlSet\Enum\DISPLAY");
        let mut root_key: HKEY = std::ptr::null_mut();
        if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, root_path.as_ptr(), 0, KEY_READ, &mut root_key) }
            != ERROR_SUCCESS
        {
            return out;
        }
        for model_key_name in enum_subkeys(root_key) {
            let wmodel = to_wide_null(&model_key_name);
            let mut model_key: HKEY = std::ptr::null_mut();
            if unsafe { RegOpenKeyExW(root_key, wmodel.as_ptr(), 0, KEY_READ, &mut model_key) }
                != ERROR_SUCCESS
            {
                continue;
            }
            for inst_name in enum_subkeys(model_key) {
                let param_sub = to_wide_null(&format!(r"{inst_name}\Device Parameters"));
                let mut param_key: HKEY = std::ptr::null_mut();
                if unsafe { RegOpenKeyExW(model_key, param_sub.as_ptr(), 0, KEY_READ, &mut param_key) }
                    != ERROR_SUCCESS
                {
                    continue;
                }
                let wval = to_wide_null("EDID");
                let mut val_type: REG_VALUE_TYPE = 0;
                let mut size: u32 = 0;
                let rc = unsafe {
                    RegQueryValueExW(
                        param_key,
                        wval.as_ptr(),
                        std::ptr::null_mut(),
                        &mut val_type,
                        std::ptr::null_mut(),
                        &mut size,
                    )
                };
                if (rc == ERROR_SUCCESS || rc == ERROR_INSUFFICIENT_BUFFER)
                    && val_type == REG_BINARY
                    && (128..=2048).contains(&size)
                {
                    let mut raw = vec![0u8; size as usize];
                    if unsafe {
                        RegQueryValueExW(
                            param_key,
                            wval.as_ptr(),
                            std::ptr::null_mut(),
                            &mut val_type,
                            raw.as_mut_ptr(),
                            &mut size,
                        )
                    } == ERROR_SUCCESS
                        && let Some(parsed) = parse_edid(&raw[..size as usize])
                    {
                        out.push(parsed);
                    }
                }
                unsafe { RegCloseKey(param_key) };
            }
            unsafe { RegCloseKey(model_key) };
        }
        unsafe { RegCloseKey(root_key) };
        out
    }

    /// Collects Windows security posture (UEFI, Secure Boot, TPM, VBS/HVCI).
    pub(crate) fn query_security(has_security_tpm: bool) -> SecurityInfo {
        let mut fw_type: FIRMWARE_TYPE = 0;
        let uefi_boot = if unsafe { GetFirmwareType(&mut fw_type) } != 0 {
            Some(fw_type == FirmwareTypeUefi)
        } else {
            None
        };
        let secure_boot =
            reg_read_u32(r"SYSTEM\CurrentControlSet\Control\SecureBoot\State", "UEFISecureBootEnabled")
                .map(|v| v != 0);

        let tpm_present = Some(has_security_tpm);
        let vbs_enabled = reg_read_u32(
            r"SYSTEM\CurrentControlSet\Control\DeviceGuard",
            "EnableVirtualizationBasedSecurity",
        )
        .is_some_and(|v| v != 0);
        let hvci_enabled = reg_read_u32(
            r"SYSTEM\CurrentControlSet\Control\DeviceGuard\Scenarios\HypervisorEnforcedCodeIntegrity",
            "Enabled",
        )
        .is_some_and(|v| v != 0);

        let platform_integrity = match (vbs_enabled, hvci_enabled) {
            (true, true) => Some("vbs+hvci:enabled".to_owned()),
            (true, false) => Some("vbs:enabled".to_owned()),
            _ => None,
        };

        SecurityInfo {
            uefi_boot,
            secure_boot,
            tpm_present,
            tpm_version: has_security_tpm.then(|| "2.0".to_owned()),
            tpm_vendor: None,
            disk_encryption: None,
            platform_integrity,
            secure_enclave_or_strongbox: None,
            biometrics: Vec::new(),
            verified_boot_state: None,
        }
    }

    /// Collects Windows timezone, locale, process working-set RSS, and battery-saver state.
    pub(crate) fn query_runtime_env(low_power_mode: Option<bool>) -> RuntimeEnvironmentInfo {
        let mut dtzi = DYNAMIC_TIME_ZONE_INFORMATION::default();
        // SAFETY: `dtzi` is a valid mutable `DYNAMIC_TIME_ZONE_INFORMATION`.
        let tz_rc = unsafe { GetDynamicTimeZoneInformation(&mut dtzi) };
        let timezone = if tz_rc != u32::MAX {
            let key = from_wide_nul(&dtzi.TimeZoneKeyName);
            let std_name = from_wide_nul(&dtzi.StandardName);
            if !key.is_empty() {
                Some(key)
            } else if !std_name.is_empty() {
                Some(std_name)
            } else {
                None
            }
        } else {
            None
        };

        let mut locale_buf = [0u16; 85];
        let loc_len = unsafe { GetUserDefaultLocaleName(locale_buf.as_mut_ptr(), locale_buf.len() as i32) };
        let locale = if loc_len > 1 {
            Some(from_wide_nul(&locale_buf))
        } else {
            None
        };

        let mut pmc = PROCESS_MEMORY_COUNTERS {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            ..Default::default()
        };
        let process_rss_bytes =
            if unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, pmc.cb) } != 0 {
                Some(pmc.WorkingSetSize as u64)
            } else {
                None
            };

        RuntimeEnvironmentInfo {
            timezone,
            locale,
            thermal_state: None,
            low_power_mode,
            process_rss_bytes,
            process_open_files_limit: None,
            cgroup_limits: None,
            pressure: None,
        }
    }
}
