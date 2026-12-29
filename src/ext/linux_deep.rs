//! Deep Linux hardware, security, accelerator, container quota, PSI, storage, and routing probes.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::Path;

#[cfg(feature = "nsh")]
use nsh_core::element::JsObject;
use serde::{Deserialize, Serialize};

use crate::common::{
    AcceleratorInfo, CgroupLimitsInfo, DeviceSensorInfo, DiskIoStats, NetworkConfigInfo, PressureStallInfo,
    SecurityInfo, WifiLinkInfo, pci_vendor_name,
};
use crate::ext::linux::{LinuxDrmCard, LinuxPciDevice};
use crate::fs_util::{
    MAX_TELEMETRY_FILE_BYTES, read_bytes_bounded, read_dir_names, read_symlink_basename, read_text,
    read_trimmed, read_u32, read_u64,
};

/// NVMe controller metadata from `/sys/class/nvme/nvme*`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "nsh", derive(JsObject))]
pub struct LinuxNvmeController {
    /// Controller directory name (`"nvme0"`, ...).
    pub name: String,
    /// Controller model string (`model`).
    pub model: Option<String>,
    /// Controller serial number (`serial`).
    pub serial: Option<String>,
    /// Firmware revision (`firmware_rev`).
    pub firmware_rev: Option<String>,
    /// Transport (`"pcie"`, `"tcp"`, `"rdma"`, `"fc"`, ...).
    pub transport: Option<String>,
    /// Controller operational state (`"live"`, `"resetting"`, ...).
    pub state: Option<String>,
    /// NVMe subsystem NQN (`subsysnqn`).
    pub subsysnqn: Option<String>,
}

/// Thunderbolt / USB4 device entry from `/sys/bus/thunderbolt/devices/*`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "nsh", derive(JsObject))]
pub struct LinuxThunderboltDevice {
    /// Sysfs device ID (for example `"0-0"`, `"0-1"`).
    pub id: String,
    /// Device name (`device_name`).
    pub device_name: Option<String>,
    /// Vendor name (`vendor_name`).
    pub vendor_name: Option<String>,
    /// Authorization state (`authorized == 1`).
    pub authorized: Option<bool>,
    /// Thunderbolt/USB4 generation (`generation`).
    pub generation: Option<u32>,
    /// Receive link speed string (`rx_speed`).
    pub rx_speed: Option<String>,
    /// Transmit link speed string (`tx_speed`).
    pub tx_speed: Option<String>,
}

/// Intel/AMD RAPL energy domain under `/sys/class/powercap/intel-rapl*`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "nsh", derive(JsObject))]
pub struct LinuxRaplDomain {
    /// Sysfs directory name (for example `"intel-rapl:0"`, `"intel-rapl:0:0"`).
    pub id: String,
    /// Domain label (for example `"package-0"`, `"core"`, `"dram"`).
    pub name: Option<String>,
    /// Cumulative energy counter in microjoules (`energy_uj`), when readable.
    pub energy_uj: Option<u64>,
    /// Wrap-around maximum energy range in microjoules (`max_energy_range_uj`).
    pub max_energy_range_uj: Option<u64>,
}

/// Active swap area parsed from `/proc/swaps`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "nsh", derive(JsObject))]
pub struct LinuxSwapEntry {
    /// Swap device or file path (for example `"/dev/zram0"`, `"/swapfile"`).
    pub filename: String,
    /// Swap kind (`"partition"`, `"file"`).
    pub swap_type: String,
    /// Total swap size in bytes.
    pub size_bytes: u64,
    /// Currently used swap bytes.
    pub used_bytes: u64,
    /// Kernel swap priority.
    pub priority: i32,
}

/// Parses `/proc/diskstats` into cumulative block-device I/O statistics.
pub fn parse_proc_diskstats(content: &str) -> Vec<DiskIoStats> {
    let mut out = Vec::new();
    for line in content.lines() {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 14 {
            continue;
        }
        let device = cols[2];
        // Skip loop/ram devices with zero I/O to keep snapshots focused on real block I/O.
        let Ok(reads_completed) = cols[3].parse::<u64>() else {
            continue;
        };
        let Ok(sectors_read) = cols[5].parse::<u64>() else {
            continue;
        };
        let Ok(read_time_ms) = cols[6].parse::<u64>() else {
            continue;
        };
        let Ok(writes_completed) = cols[7].parse::<u64>() else {
            continue;
        };
        let Ok(sectors_written) = cols[9].parse::<u64>() else {
            continue;
        };
        let Ok(write_time_ms) = cols[10].parse::<u64>() else {
            continue;
        };
        let Ok(in_flight) = cols[11].parse::<u64>() else {
            continue;
        };

        if (device.starts_with("loop") || device.starts_with("ram"))
            && reads_completed == 0
            && writes_completed == 0
        {
            continue;
        }

        out.push(DiskIoStats {
            device: device.to_owned(),
            reads_completed,
            writes_completed,
            read_bytes: sectors_read.saturating_mul(512),
            write_bytes: sectors_written.saturating_mul(512),
            read_time_ms,
            write_time_ms,
            in_flight,
        });
    }
    out
}

/// Parses `/proc/swaps` entries.
pub fn parse_proc_swaps(content: &str) -> Vec<LinuxSwapEntry> {
    let mut entries = Vec::new();
    for line in content.lines().skip(1) {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 5 {
            continue;
        }
        let (Ok(size_kb), Ok(used_kb), Ok(priority)) =
            (cols[2].parse::<u64>(), cols[3].parse::<u64>(), cols[4].parse::<i32>())
        else {
            continue;
        };
        entries.push(LinuxSwapEntry {
            filename: cols[0].to_owned(),
            swap_type: cols[1].to_owned(),
            size_bytes: size_kb.saturating_mul(1024),
            used_bytes: used_kb.saturating_mul(1024),
            priority,
        });
    }
    entries
}

/// Parses a single `/proc/pressure/{cpu,memory,io}` file into `(some_avg10, full_avg10)`.
pub fn parse_psi_file(content: &str) -> (Option<f64>, Option<f64>) {
    let mut some_avg10 = None;
    let mut full_avg10 = None;
    for line in content.lines() {
        let mut parts = line.split_whitespace();
        let Some(kind) = parts.next() else {
            continue;
        };
        let avg10 = parts
            .find_map(|tok| tok.strip_prefix("avg10="))
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.is_finite());
        match kind {
            "some" => some_avg10 = avg10,
            "full" => full_avg10 = avg10,
            _ => {},
        }
    }
    (some_avg10, full_avg10)
}

/// Collects Linux PSI (Pressure Stall Information) from `<root>/proc/pressure/*`.
pub fn collect_pressure_at(root: &Path) -> Option<PressureStallInfo> {
    let cpu = read_text(&root.join("proc/pressure/cpu")).map(|s| parse_psi_file(&s));
    let mem = read_text(&root.join("proc/pressure/memory")).map(|s| parse_psi_file(&s));
    let io = read_text(&root.join("proc/pressure/io")).map(|s| parse_psi_file(&s));
    if cpu.is_none() && mem.is_none() && io.is_none() {
        return None;
    }
    Some(PressureStallInfo {
        cpu_some_avg10: cpu.and_then(|(s, _)| s),
        memory_some_avg10: mem.and_then(|(s, _)| s),
        memory_full_avg10: mem.and_then(|(_, f)| f),
        io_some_avg10: io.and_then(|(s, _)| s),
        io_full_avg10: io.and_then(|(_, f)| f),
    })
}

/// Collects container/process cgroup v2 (or v1 fallback) CPU and memory quotas under `root`.
pub fn collect_cgroup_limits_at(root: &Path) -> Option<CgroupLimitsInfo> {
    let cg_root = root.join("sys/fs/cgroup");
    if !cg_root.exists() {
        return None;
    }

    // Resolve current process's cgroup v2 relative path from `/proc/self/cgroup` (`0::/path`).
    let self_rel = read_text(&root.join("proc/self/cgroup")).and_then(|raw| {
        raw.lines().find_map(|line| {
            let rel = line.strip_prefix("0::")?;
            Some(rel.trim_start_matches('/').to_owned())
        })
    });

    let candidate_dir = self_rel
        .as_deref()
        .filter(|rel| !rel.is_empty())
        .map(|rel| cg_root.join(rel))
        .filter(|p| p.is_dir())
        .unwrap_or_else(|| cg_root.clone());

    let mut cpu_quota_cores = None;
    let mut memory_max_bytes = None;
    let mut oom_events = None;

    // cgroup v2 `cpu.max`: "<quota|max> <period>"
    if let Some(raw) =
        read_trimmed(&candidate_dir.join("cpu.max")).or_else(|| read_trimmed(&cg_root.join("cpu.max")))
    {
        let mut parts = raw.split_whitespace();
        if let (Some(quota_str), Some(period_str)) = (parts.next(), parts.next())
            && quota_str != "max"
            && let (Ok(quota), Ok(period)) = (quota_str.parse::<f64>(), period_str.parse::<f64>())
            && quota > 0.0
            && period > 0.0
        {
            cpu_quota_cores = Some((quota / period * 1000.0).round() / 1000.0);
        }
    }

    // cgroup v2 `memory.max` & `memory.current` & `memory.events`
    if let Some(raw) =
        read_trimmed(&candidate_dir.join("memory.max")).or_else(|| read_trimmed(&cg_root.join("memory.max")))
        && raw != "max"
    {
        memory_max_bytes = raw.parse::<u64>().ok();
    }
    let mut memory_current_bytes =
        read_u64(&candidate_dir.join("memory.current")).or_else(|| read_u64(&cg_root.join("memory.current")));
    if let Some(events) =
        read_text(&candidate_dir.join("memory.events")).or_else(|| read_text(&cg_root.join("memory.events")))
    {
        oom_events = events.lines().find_map(|line| {
            let (k, v) = line.split_once(' ')?;
            (k == "oom_kill" || k == "oom")
                .then(|| v.trim().parse::<u64>().ok())
                .flatten()
        });
    }

    // cgroup v1 fallback if v2 files were absent.
    if cpu_quota_cores.is_none()
        && let (Some(quota), Some(period)) = (
            read_trimmed(&cg_root.join("cpu/cpu.cfs_quota_us")).and_then(|s| s.parse::<i64>().ok()),
            read_trimmed(&cg_root.join("cpu/cpu.cfs_period_us")).and_then(|s| s.parse::<i64>().ok()),
        )
        && quota > 0
        && period > 0
    {
        cpu_quota_cores = Some(((quota as f64 / period as f64) * 1000.0).round() / 1000.0);
    }
    if memory_max_bytes.is_none()
        && let Some(limit) = read_u64(&cg_root.join("memory/memory.limit_in_bytes"))
        && limit < (1u64 << 60)
    {
        memory_max_bytes = Some(limit);
    }
    if memory_current_bytes.is_none() {
        memory_current_bytes = read_u64(&cg_root.join("memory/memory.usage_in_bytes"));
    }

    if cpu_quota_cores.is_none()
        && memory_max_bytes.is_none()
        && memory_current_bytes.is_none()
        && oom_events.is_none()
    {
        return None;
    }

    Some(CgroupLimitsInfo {
        cpu_quota_cores,
        memory_max_bytes,
        memory_current_bytes,
        oom_events,
    })
}

/// Collects Linux default gateways, DNS resolvers, and `/proc/net/wireless` link stats under `root`.
pub fn collect_network_config_at(root: &Path) -> NetworkConfigInfo {
    let mut primary_interface = None;
    let mut default_gateways = Vec::new();
    let mut seen_gw = BTreeSet::new();

    if let Some(route_raw) = read_text(&root.join("proc/net/route")) {
        for line in route_raw.lines().skip(1) {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() < 4 {
                continue;
            }
            let iface = cols[0];
            let dest = cols[1];
            let gw_hex = cols[2];
            let flags = u32::from_str_radix(cols[3], 16).unwrap_or(0);
            // RTF_UP (0x1) and default route (destination == 00000000).
            if dest == "00000000" && (flags & 0x1) != 0 {
                if primary_interface.is_none() {
                    primary_interface = Some(iface.to_owned());
                }
                if let Ok(raw_ip) = u32::from_str_radix(gw_hex, 16)
                    && raw_ip != 0
                {
                    let ip = Ipv4Addr::from(raw_ip.to_ne_bytes()).to_string();
                    if seen_gw.insert(ip.clone()) {
                        default_gateways.push(ip);
                    }
                }
            }
        }
    }

    if let Some(route6_raw) = read_text(&root.join("proc/net/ipv6_route")) {
        for line in route6_raw.lines() {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() < 10 {
                continue;
            }
            // Default IPv6 route: dest=0000...0000, prefix=00, gateway!=0000...0000
            if cols[0] == "00000000000000000000000000000000"
                && cols[1] == "00"
                && cols[4] != "00000000000000000000000000000000"
            {
                if primary_interface.is_none() {
                    primary_interface = Some(cols[9].to_owned());
                }
                if let Some(ip6) = parse_hex_ipv6(cols[4])
                    && seen_gw.insert(ip6.clone())
                {
                    default_gateways.push(ip6);
                }
            }
        }
    }

    let mut dns_servers = Vec::new();
    let mut search_domains = Vec::new();
    if let Some(resolv) = read_text(&root.join("etc/resolv.conf")) {
        for raw_line in resolv.lines() {
            let line = raw_line.split('#').next().unwrap_or("").trim();
            let mut parts = line.split_whitespace();
            match parts.next() {
                Some("nameserver") => {
                    if let Some(addr) = parts.next()
                        && !dns_servers.iter().any(|s| s == addr)
                    {
                        dns_servers.push(addr.to_owned());
                    }
                },
                Some("search") | Some("domain") => {
                    for dom in parts {
                        if !search_domains.iter().any(|d| d == dom) {
                            search_domains.push(dom.to_owned());
                        }
                    }
                },
                _ => {},
            }
        }
    }

    let mut wifi_links = Vec::new();
    if let Some(wireless) = read_text(&root.join("proc/net/wireless")) {
        for line in wireless.lines().skip(2) {
            let Some((iface_part, rest)) = line.split_once(':') else {
                continue;
            };
            let iface = iface_part.trim();
            if iface.is_empty() {
                continue;
            }
            let cols: Vec<&str> = rest.split_whitespace().collect();
            if cols.len() < 4 {
                continue;
            }
            let parse_metric = |tok: &str| tok.trim_end_matches('.').parse::<f64>().ok();
            let signal_dbm = parse_metric(cols[2]).map(|v| if v > 0.0 { v - 256.0 } else { v });
            let noise_dbm = parse_metric(cols[3]).and_then(|v| {
                let adj = if v > 0.0 { v - 256.0 } else { v };
                (adj < 0.0 && adj > -200.0).then_some(adj)
            });
            wifi_links.push(WifiLinkInfo {
                interface: iface.to_owned(),
                ssid: None,
                bssid: None,
                frequency_mhz: None,
                channel: None,
                signal_dbm,
                noise_dbm,
                tx_rate_mbps: None,
                standard: None,
            });
        }
    }

    NetworkConfigInfo {
        primary_interface,
        default_gateways,
        dns_servers,
        search_domains,
        wifi_links,
    }
}

fn parse_hex_ipv6(hex: &str) -> Option<String> {
    if hex.len() != 32 {
        return None;
    }
    let mut bytes = [0u8; 16];
    for (idx, chunk) in bytes.iter_mut().enumerate() {
        let slice = hex.get(idx * 2..idx * 2 + 2)?;
        *chunk = u8::from_str_radix(slice, 16).ok()?;
    }
    Some(Ipv6Addr::from(bytes).to_string())
}

/// Collects Linux security posture (UEFI, Secure Boot, TPM, Lockdown, SELinux/AppArmor, LUKS) under `root`.
pub fn collect_security_at(root: &Path) -> SecurityInfo {
    let efi_dir = root.join("sys/firmware/efi");
    let uefi_boot = Some(efi_dir.exists());

    // UEFI SecureBoot efivar has 4-byte attribute header followed by 1-byte value (`1` = enabled).
    let secure_boot =
        read_bytes_bounded(&efi_dir.join("efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c"), 64)
            .and_then(|bytes| bytes.get(4).map(|&b| b == 1));

    let tpm0 = root.join("sys/class/tpm/tpm0");
    let tpm_present = Some(tpm0.exists());
    let tpm_version = if tpm0.exists() {
        read_trimmed(&tpm0.join("tpm_version_major")).map(|v| format!("{v}.0"))
    } else {
        None
    };
    let tpm_vendor = if tpm0.exists() {
        read_trimmed(&tpm0.join("device/description")).or_else(|| read_trimmed(&tpm0.join("device/id")))
    } else {
        None
    };

    // Detect dm-crypt / LUKS volumes via `/sys/block/dm-*/dm/uuid` prefix `CRYPT-LUKS`.
    let mut disk_encryption = None;
    for blk in read_dir_names(&root.join("sys/block")) {
        if let Some(uuid) = read_trimmed(&root.join("sys/block").join(&blk).join("dm/uuid")) {
            let upper = uuid.to_ascii_uppercase();
            if upper.starts_with("CRYPT-LUKS") {
                disk_encryption = Some("dm-crypt/luks".to_owned());
                break;
            } else if upper.starts_with("CRYPT-") {
                disk_encryption = Some("dm-crypt".to_owned());
            }
        }
    }

    // SELinux or AppArmor MAC enforcement status.
    let platform_integrity = if let Some(enforce) = read_trimmed(&root.join("sys/fs/selinux/enforce")) {
        if enforce == "1" {
            Some("selinux:enforcing".to_owned())
        } else {
            Some("selinux:permissive".to_owned())
        }
    } else if let Some(aa) = read_trimmed(&root.join("sys/module/apparmor/parameters/enabled")) {
        if aa.eq_ignore_ascii_case("y") || aa == "1" {
            Some("apparmor:enabled".to_owned())
        } else {
            Some("apparmor:disabled".to_owned())
        }
    } else {
        None
    };

    // Kernel lockdown mode: `[none] integrity confidentiality` -> extract bracketed active token.
    let verified_boot_state = read_trimmed(&root.join("sys/kernel/security/lockdown")).map(|raw| {
        let active = raw
            .split_whitespace()
            .find_map(|t| t.strip_prefix('[').and_then(|s| s.strip_suffix(']')))
            .unwrap_or(&raw);
        format!("lockdown:{active}")
    });

    SecurityInfo {
        uefi_boot,
        secure_boot,
        tpm_present,
        tpm_version,
        tpm_vendor,
        disk_encryption,
        platform_integrity,
        secure_enclave_or_strongbox: None,
        biometrics: Vec::new(),
        verified_boot_state,
    }
}

/// Enumerates dedicated Linux AI/NPU accelerators (`/sys/class/accel`, PCI class `0x12`, GPU compute).
pub fn collect_accelerators_at(
    root: &Path,
    pci_devices: &[LinuxPciDevice],
    drm_cards: &[LinuxDrmCard],
) -> Vec<AcceleratorInfo> {
    let mut out = Vec::new();
    let mut seen_pci = BTreeSet::new();

    // 1. Linux DRM/Accel subsystem (`/sys/class/accel/accel*`, used by Intel NPU `intel_vpu`, AMD XDNA, Habana).
    let accel_dir = root.join("sys/class/accel");
    for name in read_dir_names(&accel_dir) {
        if !name.starts_with("accel") {
            continue;
        }
        let dev_dir = accel_dir.join(&name).join("device");
        let driver = read_symlink_basename(&dev_dir.join("driver"));
        let pci_slot = read_symlink_basename(&dev_dir);
        let vendor = pci_slot
            .as_deref()
            .and_then(|slot| pci_devices.iter().find(|p| p.address == slot))
            .and_then(|p| pci_vendor_name(p.vendor_id))
            .map(str::to_owned);
        if let Some(slot) = &pci_slot {
            seen_pci.insert(slot.clone());
        }
        let display_name = match driver.as_deref() {
            Some("intel_vpu") => "Intel NPU".to_owned(),
            Some("amdxdna") => "AMD XDNA NPU".to_owned(),
            Some(d) => format!("{d} ({name})"),
            None => name.clone(),
        };
        out.push(AcceleratorInfo {
            name: display_name,
            kind: "npu".to_owned(),
            vendor,
            driver,
            device_path: Some(format!("/dev/accel/{name}")),
            unified_memory: None,
            compute_backends: vec!["accel".to_owned()],
            memory_bytes: None,
        });
    }

    // 2. PCI class `0x12` (Processing Accelerator) devices not already represented under `/sys/class/accel`.
    for pci in pci_devices {
        if ((pci.class_code >> 16) & 0xFF) == 0x12 && seen_pci.insert(pci.address.clone()) {
            let vendor = pci_vendor_name(pci.vendor_id).map(str::to_owned);
            let name = format!(
                "{} Accelerator {:04x}:{:04x}",
                vendor.as_deref().unwrap_or("PCI"),
                pci.vendor_id,
                pci.device_id
            );
            out.push(AcceleratorInfo {
                name,
                kind: "npu".to_owned(),
                vendor,
                driver: pci.driver.clone(),
                device_path: Some(pci.address.clone()),
                unified_memory: None,
                compute_backends: Vec::new(),
                memory_bytes: None,
            });
        }
    }

    // 3. GPU compute capabilities inferred from active DRM drivers.
    for card in drm_cards {
        let Some(driver) = card.driver.as_deref() else {
            continue;
        };
        let mut backends = Vec::new();
        match driver {
            "nvidia" => backends.extend(["cuda".to_owned(), "vulkan".to_owned(), "opencl".to_owned()]),
            "amdgpu" => backends.extend(["rocm".to_owned(), "vulkan".to_owned(), "opencl".to_owned()]),
            "i915" | "xe" => {
                backends.extend(["level-zero".to_owned(), "vulkan".to_owned(), "opencl".to_owned()])
            },
            _ => backends.push("vulkan".to_owned()),
        }
        let vendor = card.vendor_id.and_then(pci_vendor_name).map(str::to_owned);
        out.push(AcceleratorInfo {
            name: format!("{} ({})", card.card, driver),
            kind: "gpu_compute".to_owned(),
            vendor,
            driver: Some(driver.to_owned()),
            device_path: Some(format!("/dev/dri/{}", card.card)),
            unified_memory: Some(card.vram_total_bytes.is_none()),
            compute_backends: backends,
            memory_bytes: card.vram_total_bytes,
        });
    }

    out
}

/// Enumerates NVMe controllers under `<root>/sys/class/nvme/nvme*`.
pub fn collect_nvme_controllers_at(root: &Path) -> Vec<LinuxNvmeController> {
    let nvme_dir = root.join("sys/class/nvme");
    let mut out = Vec::new();
    for name in read_dir_names(&nvme_dir) {
        if !name.starts_with("nvme") {
            continue;
        }
        let dir = nvme_dir.join(&name);
        out.push(LinuxNvmeController {
            name,
            model: read_trimmed(&dir.join("model")),
            serial: read_trimmed(&dir.join("serial")),
            firmware_rev: read_trimmed(&dir.join("firmware_rev")),
            transport: read_trimmed(&dir.join("transport")),
            state: read_trimmed(&dir.join("state")),
            subsysnqn: read_trimmed(&dir.join("subsysnqn")),
        });
    }
    out
}

/// Enumerates Thunderbolt / USB4 devices under `<root>/sys/bus/thunderbolt/devices/*`.
pub fn collect_thunderbolt_at(root: &Path) -> Vec<LinuxThunderboltDevice> {
    let tb_dir = root.join("sys/bus/thunderbolt/devices");
    let mut out = Vec::new();
    for id in read_dir_names(&tb_dir) {
        if id.starts_with("domain") || id.contains('.') {
            continue;
        }
        let dir = tb_dir.join(&id);
        let device_name = read_trimmed(&dir.join("device_name"));
        let vendor_name = read_trimmed(&dir.join("vendor_name"));
        let generation = read_u32(&dir.join("generation"));
        if device_name.is_none() && vendor_name.is_none() && generation.is_none() {
            continue;
        }
        out.push(LinuxThunderboltDevice {
            id,
            device_name,
            vendor_name,
            authorized: read_u32(&dir.join("authorized")).map(|v| v != 0),
            generation,
            rx_speed: read_trimmed(&dir.join("rx_speed")),
            tx_speed: read_trimmed(&dir.join("tx_speed")),
        });
    }
    out
}

/// Enumerates RAPL energy domains under `<root>/sys/class/powercap/intel-rapl*`.
pub fn collect_rapl_at(root: &Path) -> Vec<LinuxRaplDomain> {
    let cap_dir = root.join("sys/class/powercap");
    let mut out = Vec::new();
    for id in read_dir_names(&cap_dir) {
        if !id.starts_with("intel-rapl:") {
            continue;
        }
        let dir = cap_dir.join(&id);
        out.push(LinuxRaplDomain {
            id,
            name: read_trimmed(&dir.join("name")),
            energy_uj: read_u64(&dir.join("energy_uj")),
            max_energy_range_uj: read_u64(&dir.join("max_energy_range_uj")),
        });
    }
    out
}

/// Enumerates Linux Industrial I/O (IIO) motion and ambient sensors under `<root>/sys/bus/iio/devices/*`.
pub fn collect_iio_sensors_at(root: &Path) -> Vec<DeviceSensorInfo> {
    let iio_dir = root.join("sys/bus/iio/devices");
    let mut out = Vec::new();
    for id in read_dir_names(&iio_dir) {
        if !id.starts_with("iio:device") {
            continue;
        }
        let dir = iio_dir.join(&id);
        let name = read_trimmed(&dir.join("name")).unwrap_or_else(|| id.clone());
        let files = read_dir_names(&dir);
        let sensor_type = if files.iter().any(|f| f.starts_with("in_accel_")) {
            "accelerometer"
        } else if files.iter().any(|f| f.starts_with("in_anglvel_")) {
            "gyroscope"
        } else if files.iter().any(|f| f.starts_with("in_magn_")) {
            "magnetometer"
        } else if files.iter().any(|f| f.starts_with("in_illuminance_")) {
            "light"
        } else if files.iter().any(|f| f.starts_with("in_pressure_")) {
            "barometer"
        } else if files.iter().any(|f| f.starts_with("in_proximity_")) {
            "proximity"
        } else {
            "iio"
        };
        out.push(DeviceSensorInfo {
            name,
            sensor_type: sensor_type.to_owned(),
            vendor: None,
            resolution: None,
            min_delay_us: None,
        });
    }
    out
}

/// Counts loaded kernel modules in `/proc/modules`.
pub fn count_proc_modules(content: &str) -> u32 {
    content
        .lines()
        .filter(|l| !l.trim().is_empty())
        .count()
        .min(u32::MAX as usize) as u32
}

/// Reads current process resident set size (`VmRSS`) in bytes from `<root>/proc/self/status`.
pub fn collect_self_rss_bytes_at(root: &Path) -> Option<u64> {
    let raw = read_text(&root.join("proc/self/status"))?;
    raw.lines().find_map(|line| {
        let rest = line.strip_prefix("VmRSS:")?.trim();
        let kb = rest.split_whitespace().next()?.parse::<u64>().ok()?;
        Some(kb.saturating_mul(1024))
    })
}

/// Detects system timezone and locale on Linux/Unix from environment and `/etc/timezone` or `/etc/localtime`.
pub fn detect_timezone_and_locale(root: &Path) -> (Option<String>, Option<String>) {
    let tz = std::env::var("TZ")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| read_trimmed(&root.join("etc/timezone")))
        .or_else(|| {
            std::fs::read_link(root.join("etc/localtime")).ok().and_then(|p| {
                let s = p.to_string_lossy();
                s.split_once("zoneinfo/").map(|(_, zone)| zone.to_owned())
            })
        });
    let locale = std::env::var("LC_ALL")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| std::env::var("LANG").ok().filter(|v| !v.trim().is_empty()));
    (tz, locale)
}

/// Reads bounded EDID bytes for a Linux DRM connector directory (`<connector_dir>/edid`).
pub fn read_drm_connector_edid(connector_dir: &Path) -> Option<crate::edid::EdidInfo> {
    let raw = read_bytes_bounded(&connector_dir.join("edid"), MAX_TELEMETRY_FILE_BYTES)?;
    crate::edid::parse_edid(&raw)
}
