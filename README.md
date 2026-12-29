# hwif

Cross-platform pure-Rust hardware and target device telemetry library with a normalized `common` layer and rich native `ext` payloads for **Linux**, **macOS**, **Windows**, **iOS**, **Android**, and **Web / WASM**.

- **Zero framework lock-in**: default build depends only on `serde` plus minimal OS bindings (`libc` on Unix, `windows-sys` on Windows).
- **Two-layer architecture**:
  - `hwif::common` (`HardwareSnapshot`): `platform`, `system`, `cpu`, `memory`, `disks`, `disk_io`, `gpus`, `displays`, `network`, `network_config`, `power`, `sensors`, `peripherals`, `security`, `accelerators`, and `runtime_env`.
  - `hwif::ext`: native platform extensions (`LinuxExtInfo`, `MacosExtInfo`, `WindowsExtInfo`, `IosExtInfo`, `AndroidExtInfo`, `WebExtInfo`).
- **Built-in pure-Rust binary decoders**: SMBIOS (`hwif::smbios`, DSP0134 + Windows `RSMB`) and EDID (`hwif::edid`, EDID 1.3/1.4 + CTA-861 HDR).
- **Native Shell (`nsh`) ecosystem**: for Native Shell JS/TSX apps, see [`nsh-hwinfo`](https://github.com/honsunrise/nsh-hwinfo), which builds on `hwif` with the optional `nsh` feature and capability authorization.

## Installation

```toml
[dependencies]
hwif = "0.1"
```

## Usage

```rust
fn main() {
    let snap = hwif::snapshot();
    println!("OS: {} ({})", snap.system.os_name, snap.platform.arch);
    println!("CPU: {:?} ({} logical cores)", snap.cpu.brand, snap.cpu.logical_cores);
    println!("Memory: {} / {} bytes", snap.memory.used_bytes, snap.memory.total_bytes);
    println!("Security: UEFI={:?}, TPM={:?}", snap.security.uefi_boot, snap.security.tpm_present);
    println!("Accelerators: {}", snap.accelerators.len());
}
```

Run the included CLI example:

```sh
cargo run --example inspect
cargo run --example inspect -- --json
```

## Platform Coverage

| Platform | Native Sources |
| --- | --- |
| **Linux** | `sysfs`, `procfs`, DMI/SMBIOS, DRM + EDID, PCI, USB, `hwmon`, thermal zones, `power_supply`, NVMe, Thunderbolt, RAPL, IIO, cgroup v1/v2 quotas, PSI, `/proc/diskstats`, routing/DNS/wireless, TPM/UEFI/Secure Boot/SELinux/AppArmor/LUKS, `/sys/class/accel` |
| **macOS** | `sysctlbyname` (Apple Silicon P/E cores, caches, ISA features, Rosetta 2), Mach (`host_statistics64`, `host_processor_info`), `getfsstat`, IOKit (`AppleSmartBattery`, USB, PCI, thermal warning), CoreGraphics displays, SystemConfiguration (interface media, router, DNS), CoreAudio, `csr_get_active_config`, Metal/ANE |
| **Windows** | Win32 `GetNativeSystemInfo`, `GetLogicalProcessorInformationEx`, `GetSystemTimes`, `GlobalMemoryStatusEx`, `K32EnumPageFilesW`, `RSMB` SMBIOS, `GetAdaptersAddresses`/`GetIfEntry2`, DXGI 64-bit VRAM, `IOCTL_STORAGE_QUERY_PROPERTY`/`IOCTL_DISK_PERFORMANCE`, HiDPI + Registry EDID, `SetupAPI` peripherals & `ComputeAccelerator`, UEFI/Secure Boot/TPM/VBS/HVCI |
| **iOS** | Darwin `sysctlbyname`, Mach VM & CPU stats, `getfsstat`, `NSProcessInfo` (`thermalState`, `isLowPowerModeEnabled`), `UIDevice` battery, `UIScreen` scale/ProMotion/P3 gamut, `MTLCreateSystemDefaultDevice`, Secure Enclave & ANE |
| **Android** | Bionic `__system_property_read_callback` (`ro.*` SoC, ABI, security patch, Verified Boot, bootloader, crypto, LCD density, OpenGL ES/Vulkan), Linux `procfs`/`sysfs`, NDK `AThermalManager` & `ASensorManager`, Vulkan `libvulkan.so` GPU probing |
| **Web / WASM** | Target endianness/pointer width, WASM target features (`simd128`, `atomics`, `bulk-memory`), plus structured host-injectable browser telemetry fields (WebGPU, WebGL, Screen/HDR, Storage, Network, Battery) |

## License

Licensed under the Apache License, Version 2.0 ([LICENSE-APACHE](./LICENSE-APACHE)).
