//! Standalone pure-Rust CLI example inspecting all hardware and OS telemetry collected by `hwif`.
//!
//! Run with:
//! ```sh
//! cargo run --example inspect
//! cargo run --example inspect -- --json
//! ```

fn fmt_bytes(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KiB", "MiB", "GiB", "TiB"];
    let mut val = bytes as f64;
    let mut idx = 0;
    while val >= 1024.0 && idx + 1 < UNITS.len() {
        val /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{bytes} B")
    } else {
        format!("{val:.1} {}", UNITS[idx])
    }
}

fn main() {
    let snap = hwif::snapshot();
    if std::env::args().any(|a| a == "--json") {
        println!(
            "{}",
            serde_json::to_string_pretty(&snap).expect("snapshot serialization should succeed")
        );
        return;
    }

    println!(
        "Platform : {} ({}, {}-bit, {})",
        snap.platform.os, snap.platform.arch, snap.platform.pointer_width, snap.platform.endianness
    );
    println!(
        "System   : {} | Kernel: {} | Host: {}",
        snap.system
            .os_pretty_name
            .as_deref()
            .unwrap_or(&snap.system.os_name),
        snap.system.kernel_version.as_deref().unwrap_or("n/a"),
        snap.system.hostname.as_deref().unwrap_or("n/a"),
    );
    println!(
        "CPU      : {} | Cores: {:?} physical / {} logical | Usage: {}",
        snap.cpu.brand.as_deref().unwrap_or("unknown"),
        snap.cpu.physical_cores,
        snap.cpu.logical_cores,
        snap.cpu
            .usage_percent
            .map(|u| format!("{u:.1}%"))
            .unwrap_or_else(|| "n/a".to_owned()),
    );
    println!(
        "Memory   : {} used / {} total (Swap: {} / {}) | DIMMs: {}",
        fmt_bytes(snap.memory.used_bytes),
        fmt_bytes(snap.memory.total_bytes),
        fmt_bytes(snap.memory.swap_used_bytes),
        fmt_bytes(snap.memory.swap_total_bytes),
        snap.memory.modules.len(),
    );
    println!(
        "Storage  : {} volumes | {} block I/O counters",
        snap.disks.len(),
        snap.disk_io.len()
    );
    println!(
        "Graphics : {} GPUs | {} Displays | {} Accelerators",
        snap.gpus.len(),
        snap.displays.len(),
        snap.accelerators.len()
    );
    println!(
        "Network  : {} interfaces | Gateways: {:?} | DNS: {:?}",
        snap.network.len(),
        snap.network_config.default_gateways,
        snap.network_config.dns_servers
    );
    println!(
        "Security : UEFI={:?} SecureBoot={:?} TPM={:?} ({:?}) Integrity={:?} Encryption={:?}",
        snap.security.uefi_boot,
        snap.security.secure_boot,
        snap.security.tpm_present,
        snap.security.tpm_version,
        snap.security.platform_integrity,
        snap.security.disk_encryption
    );
    println!(
        "Runtime  : TZ={:?} Locale={:?} Thermal={:?} RSS={}",
        snap.runtime_env.timezone,
        snap.runtime_env.locale,
        snap.runtime_env.thermal_state,
        snap.runtime_env
            .process_rss_bytes
            .map(fmt_bytes)
            .unwrap_or_else(|| "n/a".to_owned())
    );
    println!(
        "Sensors  : {} thermal | {} fans | {} electrical | {} motion/env",
        snap.sensors.thermals.len(),
        snap.sensors.fans.len(),
        snap.sensors.electrical.len(),
        snap.sensors.motion_and_env.len()
    );
    println!(
        "Periphs  : {} PCI | {} USB | {} input | {} audio | {} bluetooth | {} cameras",
        snap.peripherals.pci.len(),
        snap.peripherals.usb.len(),
        snap.peripherals.input.len(),
        snap.peripherals.audio.len(),
        snap.peripherals.bluetooth.len(),
        snap.peripherals.cameras.len(),
    );
}
