//! iOS-specific hardware and OS telemetry (`sysctlbyname`, Mach, `NSProcessInfo`, `UIDevice`,
//! `UIScreen`, `Metal`, and sandbox metadata).

#[cfg(feature = "nsh")]
use nsh_core::element::JsObject;
use serde::{Deserialize, Serialize};

use crate::common::{AcceleratorInfo, SecurityInfo};

/// iOS-specific native extension payload.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "nsh", derive(JsObject))]
pub struct IosExtInfo {
    /// Device hardware machine identifier (`hw.machine`, for example `"iPhone17,1"`).
    pub hw_machine: Option<String>,
    /// Device hardware board model (`hw.model`).
    pub hw_model: Option<String>,
    /// Logical CPU count (`hw.ncpu`).
    pub ncpu: Option<u32>,
    /// Physical CPU count (`hw.physicalcpu`).
    pub physical_cpu: Option<u32>,
    /// Performance-core count (`hw.perflevel0.physicalcpu`), where exposed.
    pub perf_level0_physical_cpu: Option<u32>,
    /// Efficiency-core count (`hw.perflevel1.physicalcpu`), where exposed.
    pub perf_level1_physical_cpu: Option<u32>,
    /// L1 instruction cache size in bytes (`hw.l1icachesize`).
    #[serde(default)]
    pub l1i_cache_bytes: Option<u64>,
    /// L1 data cache size in bytes (`hw.l1dcachesize`).
    #[serde(default)]
    pub l1d_cache_bytes: Option<u64>,
    /// L2 cache size in bytes (`hw.l2cachesize`).
    #[serde(default)]
    pub l2_cache_bytes: Option<u64>,
    /// Total physical RAM in bytes (`hw.memsize`).
    pub memsize_bytes: Option<u64>,
    /// iOS marketing version (`kern.osproductversion`).
    pub os_product_version: Option<String>,
    /// iOS build version (`kern.osversion`).
    pub os_build_version: Option<String>,
    /// Darwin kernel release (`kern.osrelease`).
    pub kernel_release: Option<String>,
    /// Boot timestamp in Unix epoch seconds (`kern.boottime`).
    pub boot_timestamp_secs: Option<u64>,
    /// App sandbox home directory (`HOME`), when set.
    pub sandbox_home: Option<String>,
    /// Whether running inside the iOS Simulator (`SIMULATOR_DEVICE_NAME` present).
    pub is_simulator: bool,
    /// CPU ISA feature flags queried via `hw.optional.*`.
    #[serde(default)]
    pub cpu_features: Vec<String>,
    /// Thermal pressure state from `NSProcessInfo.thermalState` (`"nominal"`, `"fair"`, `"serious"`, `"critical"`).
    #[serde(default)]
    pub thermal_state: Option<String>,
    /// Whether Low Power Mode is enabled (`NSProcessInfo.isLowPowerModeEnabled`).
    #[serde(default)]
    pub low_power_mode: Option<bool>,
    /// Battery charge percentage (`0.0..=100.0`) from `UIDevice`.
    #[serde(default)]
    pub battery_level_percent: Option<f64>,
    /// Battery state string (`"unplugged"`, `"charging"`, `"full"`) from `UIDevice`.
    #[serde(default)]
    pub battery_state: Option<String>,
    /// Main screen scale factor (`UIScreen.mainScreen.scale`, e.g. `2.0` or `3.0`).
    #[serde(default)]
    pub screen_scale: Option<f64>,
    /// Main screen maximum refresh rate in Hz (`UIScreen.mainScreen.maximumFramesPerSecond`, e.g. `60` or `120`).
    #[serde(default)]
    pub screen_max_fps: Option<u32>,
    /// Main display color gamut (`"p3"` or `"srgb"`).
    #[serde(default)]
    pub display_gamut: Option<String>,
    /// Default Metal GPU device name (`MTLCreateSystemDefaultDevice`).
    #[serde(default)]
    pub metal_gpu_name: Option<String>,
    /// Metal recommended maximum working set memory in bytes.
    #[serde(default)]
    pub metal_recommended_max_working_set_bytes: Option<u64>,
    /// iOS security posture (Secure Enclave, Data Protection).
    #[serde(default)]
    pub security: SecurityInfo,
    /// Detected Apple Neural Engine and Metal GPU accelerators.
    #[serde(default)]
    pub accelerators: Vec<AcceleratorInfo>,
}

/// Collects iOS-specific hardware metadata when compiled for iOS; returns `None` elsewhere.
#[cfg(target_os = "ios")]
pub fn collect_live() -> Option<IosExtInfo> {
    Some(ios_native::collect())
}

/// Returns `None` on non-iOS targets.
#[cfg(not(target_os = "ios"))]
pub fn collect_live() -> Option<IosExtInfo> {
    None
}

#[cfg(target_os = "ios")]
mod ios_native {
    use std::ffi::{CStr, CString, c_void};

    use super::IosExtInfo;
    use crate::common::{AcceleratorInfo, SecurityInfo};

    #[link(name = "objc")]
    unsafe extern "C" {
        fn objc_getClass(name: *const libc::c_char) -> *mut c_void;
        fn sel_registerName(name: *const libc::c_char) -> *mut c_void;
        fn objc_msgSend();
    }

    #[link(name = "Metal", kind = "framework")]
    unsafe extern "C" {
        fn MTLCreateSystemDefaultDevice() -> *mut c_void;
    }

    fn sel(name: &CStr) -> *mut c_void {
        unsafe { sel_registerName(name.as_ptr()) }
    }

    fn cls(name: &CStr) -> *mut c_void {
        unsafe { objc_getClass(name.as_ptr()) }
    }

    unsafe fn msg_send_ptr(obj: *mut c_void, s: *mut c_void) -> *mut c_void {
        let f: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            unsafe { std::mem::transmute(objc_msgSend as *const ()) };
        unsafe { f(obj, s) }
    }

    unsafe fn msg_send_isize(obj: *mut c_void, s: *mut c_void) -> isize {
        let f: unsafe extern "C" fn(*mut c_void, *mut c_void) -> isize =
            unsafe { std::mem::transmute(objc_msgSend as *const ()) };
        unsafe { f(obj, s) }
    }

    unsafe fn msg_send_u64(obj: *mut c_void, s: *mut c_void) -> u64 {
        let f: unsafe extern "C" fn(*mut c_void, *mut c_void) -> u64 =
            unsafe { std::mem::transmute(objc_msgSend as *const ()) };
        unsafe { f(obj, s) }
    }

    unsafe fn msg_send_bool(obj: *mut c_void, s: *mut c_void) -> bool {
        let f: unsafe extern "C" fn(*mut c_void, *mut c_void) -> bool =
            unsafe { std::mem::transmute(objc_msgSend as *const ()) };
        unsafe { f(obj, s) }
    }

    unsafe fn msg_send_f32(obj: *mut c_void, s: *mut c_void) -> f32 {
        let f: unsafe extern "C" fn(*mut c_void, *mut c_void) -> f32 =
            unsafe { std::mem::transmute(objc_msgSend as *const ()) };
        unsafe { f(obj, s) }
    }

    unsafe fn msg_send_f64(obj: *mut c_void, s: *mut c_void) -> f64 {
        let f: unsafe extern "C" fn(*mut c_void, *mut c_void) -> f64 =
            unsafe { std::mem::transmute(objc_msgSend as *const ()) };
        unsafe { f(obj, s) }
    }

    unsafe fn msg_send_set_bool(obj: *mut c_void, s: *mut c_void, v: bool) {
        let f: unsafe extern "C" fn(*mut c_void, *mut c_void, bool) =
            unsafe { std::mem::transmute(objc_msgSend as *const ()) };
        unsafe { f(obj, s, v) };
    }

    unsafe fn nsstring_to_rust(ns: *mut c_void) -> Option<String> {
        if ns.is_null() {
            return None;
        }
        let utf8_ptr = unsafe { msg_send_ptr(ns, sel(c"UTF8String")) }.cast::<libc::c_char>();
        if utf8_ptr.is_null() {
            return None;
        }
        let text = unsafe { CStr::from_ptr(utf8_ptr) }
            .to_string_lossy()
            .trim()
            .to_owned();
        (!text.is_empty()).then_some(text)
    }

    fn sysctl_string(name: &str) -> Option<String> {
        let cname = CString::new(name).ok()?;
        let mut size: libc::size_t = 0;
        let rc = unsafe {
            libc::sysctlbyname(cname.as_ptr(), std::ptr::null_mut(), &mut size, std::ptr::null_mut(), 0)
        };
        if rc != 0 || size == 0 || size > 64 * 1024 {
            return None;
        }
        let mut buf = vec![0u8; size];
        let rc = unsafe {
            libc::sysctlbyname(cname.as_ptr(), buf.as_mut_ptr().cast(), &mut size, std::ptr::null_mut(), 0)
        };
        if rc != 0 {
            return None;
        }
        buf.truncate(size);
        while buf.last() == Some(&0) {
            buf.pop();
        }
        let text = String::from_utf8_lossy(&buf).trim().to_owned();
        if text.is_empty() { None } else { Some(text) }
    }

    fn sysctl_u64(name: &str) -> Option<u64> {
        let cname = CString::new(name).ok()?;
        let mut val: u64 = 0;
        let mut size = std::mem::size_of::<u64>();
        let rc = unsafe {
            libc::sysctlbyname(
                cname.as_ptr(),
                (&mut val as *mut u64).cast(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        if rc == 0 && size == std::mem::size_of::<u64>() {
            return Some(val);
        }
        let mut val32: u32 = 0;
        let mut size32 = std::mem::size_of::<u32>();
        let rc32 = unsafe {
            libc::sysctlbyname(
                cname.as_ptr(),
                (&mut val32 as *mut u32).cast(),
                &mut size32,
                std::ptr::null_mut(),
                0,
            )
        };
        if rc32 == 0 && size32 == std::mem::size_of::<u32>() {
            Some(u64::from(val32))
        } else {
            None
        }
    }

    fn sysctl_boottime_secs() -> Option<u64> {
        let cname = CString::new("kern.boottime").ok()?;
        let mut tv: libc::timeval = unsafe { std::mem::zeroed() };
        let mut size = std::mem::size_of::<libc::timeval>();
        let rc = unsafe {
            libc::sysctlbyname(
                cname.as_ptr(),
                (&mut tv as *mut libc::timeval).cast(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        if rc == 0 && tv.tv_sec > 0 {
            u64::try_from(tv.tv_sec).ok()
        } else {
            None
        }
    }

    fn query_cpu_features() -> Vec<String> {
        let mut out = Vec::new();
        for (key, label) in [
            ("hw.optional.neon", "neon"),
            ("hw.optional.arm.FEAT_AES", "aes"),
            ("hw.optional.arm.FEAT_SHA256", "sha256"),
            ("hw.optional.arm.FEAT_FP16", "fp16"),
            ("hw.optional.arm.FEAT_BF16", "bf16"),
            ("hw.optional.arm.FEAT_DotProd", "dotprod"),
            ("hw.optional.arm.FEAT_I8MM", "i8mm"),
            ("hw.optional.amx_version", "amx"),
        ] {
            if sysctl_u64(key).is_some_and(|v| v > 0) {
                out.push(label.to_owned());
            }
        }
        out.sort();
        out
    }

    pub(super) fn collect() -> IosExtInfo {
        let is_simulator = std::env::var_os("SIMULATOR_DEVICE_NAME").is_some();
        let memsize_bytes = sysctl_u64("hw.memsize");

        // NSProcessInfo: thermalState & isLowPowerModeEnabled
        let (thermal_state, low_power_mode) = unsafe {
            let pi_cls = cls(c"NSProcessInfo");
            if !pi_cls.is_null() {
                let pi = msg_send_ptr(pi_cls, sel(c"processInfo"));
                if !pi.is_null() {
                    let ts = match msg_send_isize(pi, sel(c"thermalState")) {
                        0 => Some("nominal".to_owned()),
                        1 => Some("fair".to_owned()),
                        2 => Some("serious".to_owned()),
                        3 => Some("critical".to_owned()),
                        _ => None,
                    };
                    let lpm = Some(msg_send_bool(pi, sel(c"isLowPowerModeEnabled")));
                    (ts, lpm)
                } else {
                    (None, None)
                }
            } else {
                (None, None)
            }
        };

        // UIDevice: battery level & state
        let (battery_level_percent, battery_state) = unsafe {
            let dev_cls = cls(c"UIDevice");
            if !dev_cls.is_null() {
                let dev = msg_send_ptr(dev_cls, sel(c"currentDevice"));
                if !dev.is_null() {
                    let was_enabled = msg_send_bool(dev, sel(c"isBatteryMonitoringEnabled"));
                    if !was_enabled {
                        msg_send_set_bool(dev, sel(c"setBatteryMonitoringEnabled:"), true);
                    }
                    let raw_level = msg_send_f32(dev, sel(c"batteryLevel"));
                    let state_code = msg_send_isize(dev, sel(c"batteryState"));
                    if !was_enabled {
                        msg_send_set_bool(dev, sel(c"setBatteryMonitoringEnabled:"), false);
                    }
                    let level = (0.0..=1.0)
                        .contains(&raw_level)
                        .then(|| ((f64::from(raw_level) * 100.0) * 10.0).round() / 10.0);
                    let st = match state_code {
                        1 => Some("unplugged".to_owned()),
                        2 => Some("charging".to_owned()),
                        3 => Some("full".to_owned()),
                        _ => None,
                    };
                    (level, st)
                } else {
                    (None, None)
                }
            } else {
                (None, None)
            }
        };

        // UIScreen: scale, maximumFramesPerSecond, displayGamut
        let (screen_scale, screen_max_fps, display_gamut) = unsafe {
            let scr_cls = cls(c"UIScreen");
            if !scr_cls.is_null() {
                let scr = msg_send_ptr(scr_cls, sel(c"mainScreen"));
                if !scr.is_null() {
                    let scale = msg_send_f64(scr, sel(c"scale"));
                    let fps = msg_send_isize(scr, sel(c"maximumFramesPerSecond"));
                    let traits = msg_send_ptr(scr, sel(c"traitCollection"));
                    let gamut = if !traits.is_null() {
                        match msg_send_isize(traits, sel(c"displayGamut")) {
                            1 => Some("p3".to_owned()),
                            0 => Some("srgb".to_owned()),
                            _ => None,
                        }
                    } else {
                        None
                    };
                    (
                        (scale.is_finite() && scale > 0.0).then_some(scale),
                        u32::try_from(fps).ok().filter(|&v| v > 0),
                        gamut,
                    )
                } else {
                    (None, None, None)
                }
            } else {
                (None, None, None)
            }
        };

        // Metal GPU device
        let (metal_gpu_name, metal_recommended_max_working_set_bytes) = unsafe {
            let mtl = MTLCreateSystemDefaultDevice();
            if !mtl.is_null() {
                let name = nsstring_to_rust(msg_send_ptr(mtl, sel(c"name")));
                let ws = msg_send_u64(mtl, sel(c"recommendedMaxWorkingSetSize"));
                let release_f: unsafe extern "C" fn(*mut c_void, *mut c_void) =
                    std::mem::transmute(objc_msgSend as *const ());
                release_f(mtl, sel(c"release"));
                (name, (ws > 0).then_some(ws))
            } else {
                (None, None)
            }
        };

        let security = SecurityInfo {
            uefi_boot: Some(false),
            secure_boot: Some(!is_simulator),
            tpm_present: Some(false),
            tpm_version: None,
            tpm_vendor: None,
            disk_encryption: Some("ios-data-protection".to_owned()),
            platform_integrity: Some("ios-sandbox".to_owned()),
            secure_enclave_or_strongbox: Some(!is_simulator),
            biometrics: Vec::new(),
            verified_boot_state: Some(
                if is_simulator {
                    "simulator"
                } else {
                    "apple-secure-boot"
                }
                .to_owned(),
            ),
        };

        let mut accelerators = Vec::new();
        if !is_simulator {
            accelerators.push(AcceleratorInfo {
                name: "Apple Neural Engine".to_owned(),
                kind: "npu".to_owned(),
                vendor: Some("Apple".to_owned()),
                driver: Some("CoreML / ANE".to_owned()),
                device_path: None,
                unified_memory: Some(true),
                compute_backends: vec!["coreml".to_owned(), "metal".to_owned()],
                memory_bytes: memsize_bytes,
            });
        }
        if let Some(gpu_name) = &metal_gpu_name {
            accelerators.push(AcceleratorInfo {
                name: gpu_name.clone(),
                kind: "gpu_compute".to_owned(),
                vendor: Some("Apple".to_owned()),
                driver: Some("Metal".to_owned()),
                device_path: None,
                unified_memory: Some(true),
                compute_backends: vec!["metal".to_owned()],
                memory_bytes: metal_recommended_max_working_set_bytes.or(memsize_bytes),
            });
        }

        IosExtInfo {
            hw_machine: sysctl_string("hw.machine"),
            hw_model: sysctl_string("hw.model"),
            ncpu: sysctl_u64("hw.ncpu").and_then(|v| u32::try_from(v).ok()),
            physical_cpu: sysctl_u64("hw.physicalcpu").and_then(|v| u32::try_from(v).ok()),
            perf_level0_physical_cpu: sysctl_u64("hw.perflevel0.physicalcpu")
                .and_then(|v| u32::try_from(v).ok()),
            perf_level1_physical_cpu: sysctl_u64("hw.perflevel1.physicalcpu")
                .and_then(|v| u32::try_from(v).ok()),
            l1i_cache_bytes: sysctl_u64("hw.l1icachesize"),
            l1d_cache_bytes: sysctl_u64("hw.l1dcachesize"),
            l2_cache_bytes: sysctl_u64("hw.l2cachesize"),
            memsize_bytes,
            os_product_version: sysctl_string("kern.osproductversion"),
            os_build_version: sysctl_string("kern.osversion"),
            kernel_release: sysctl_string("kern.osrelease"),
            boot_timestamp_secs: sysctl_boottime_secs(),
            sandbox_home: std::env::var("HOME").ok().filter(|v| !v.is_empty()),
            is_simulator,
            cpu_features: query_cpu_features(),
            thermal_state,
            low_power_mode,
            battery_level_percent,
            battery_state,
            screen_scale,
            screen_max_fps,
            display_gamut,
            metal_gpu_name,
            metal_recommended_max_working_set_bytes,
            security,
            accelerators,
        }
    }
}
