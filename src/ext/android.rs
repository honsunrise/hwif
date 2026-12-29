//! Android-specific hardware and OS telemetry (`__system_property_read_callback` / `build.prop`,
//! SoC/ABI identity, NDK `AThermalManager` & `ASensorManager`, Vulkan physical device probing,
//! and underlying Linux sysfs/procfs hardware details).

use std::collections::BTreeMap;

#[cfg(feature = "nsh")]
use nsh_core::element::JsObject;
use serde::{Deserialize, Serialize};

use crate::common::{AcceleratorInfo, DeviceSensorInfo, DiskIoStats, NetworkConfigInfo, SecurityInfo};
use crate::ext::linux::{LinuxDeviceTreeInfo, LinuxMeminfoExt};

/// Vulkan physical GPU device entry probed via `libvulkan.so` on Android.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "nsh", derive(JsObject))]
pub struct AndroidVulkanGpu {
    /// Vulkan `deviceName` (for example `"Adreno (TM) 750"`, `"Mali-G720-Immortalis"`).
    pub name: String,
    /// PCI/Khronos vendor ID.
    pub vendor_id: u32,
    /// Device ID.
    pub device_id: u32,
    /// Vulkan API version string (for example `"1.3.275"`).
    pub api_version: String,
    /// Physical device type (`"integrated"`, `"discrete"`, `"virtual"`, `"cpu"`, `"other"`).
    pub device_type: String,
    /// Total `DEVICE_LOCAL` heap memory in bytes.
    pub vram_bytes: Option<u64>,
}

/// Android-specific native extension payload.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "nsh", derive(JsObject))]
pub struct AndroidExtInfo {
    /// `ro.product.model`.
    pub product_model: Option<String>,
    /// `ro.product.manufacturer`.
    pub product_manufacturer: Option<String>,
    /// `ro.product.brand`.
    pub product_brand: Option<String>,
    /// `ro.product.device`.
    pub product_device: Option<String>,
    /// `ro.hardware`.
    pub hardware: Option<String>,
    /// `ro.board.platform`.
    pub board_platform: Option<String>,
    /// `ro.soc.manufacturer`.
    pub soc_manufacturer: Option<String>,
    /// `ro.soc.model`.
    pub soc_model: Option<String>,
    /// `ro.build.version.release` (for example `"15"`).
    pub android_release: Option<String>,
    /// `ro.build.version.sdk` parsed as integer (for example `35`).
    pub sdk_int: Option<u32>,
    /// Supported CPU ABIs parsed from `ro.product.cpu.abilist`.
    pub cpu_abilist: Vec<String>,
    /// `ro.build.fingerprint`.
    pub build_fingerprint: Option<String>,
    /// Underlying Linux `/proc/meminfo` breakdown.
    pub meminfo: LinuxMeminfoExt,
    /// Optional Device Tree identity (`/proc/device-tree`), when readable.
    pub device_tree: Option<LinuxDeviceTreeInfo>,
    /// Android security patch level (`ro.build.version.security_patch`, e.g. `"2026-01-05"`).
    #[serde(default)]
    pub security_patch: Option<String>,
    /// Android Verified Boot state (`ro.boot.verifiedbootstate`, e.g. `"green"` / `"orange"`).
    #[serde(default)]
    pub verified_boot_state: Option<String>,
    /// Whether the bootloader is locked (`ro.boot.flash.locked == "1"`).
    #[serde(default)]
    pub bootloader_locked: Option<bool>,
    /// Reported screen density in DPI (`ro.sf.lcd_density`).
    #[serde(default)]
    pub lcd_density_dpi: Option<u32>,
    /// Dalvik/ART per-app heap growth limit (`dalvik.vm.heapgrowthlimit`).
    #[serde(default)]
    pub dalvik_heap_growth_limit: Option<String>,
    /// Vulkan hardware HAL tag (`ro.hardware.vulkan`).
    #[serde(default)]
    pub vulkan_hardware: Option<String>,
    /// OpenGL ES version string decoded from `ro.opengles.version` (for example `"3.2"`).
    #[serde(default)]
    pub opengles_version: Option<String>,
    /// Device encryption state (`ro.crypto.state`, e.g. `"encrypted"`).
    #[serde(default)]
    pub crypto_state: Option<String>,
    /// Device encryption type (`ro.crypto.type`, e.g. `"file"` for FBE).
    #[serde(default)]
    pub crypto_type: Option<String>,
    /// Whether Project Treble is enabled (`ro.treble.enabled == "true"`).
    #[serde(default)]
    pub treble_enabled: Option<bool>,
    /// Original shipping API level (`ro.product.first_api_level`).
    #[serde(default)]
    pub first_api_level: Option<u32>,
    /// NDK `AThermalManager` thermal throttling status (API 30+).
    #[serde(default)]
    pub thermal_state: Option<String>,
    /// NDK `AThermalManager` thermal headroom forecast (`0.0..=1.0+`, API 30+).
    #[serde(default)]
    pub thermal_headroom: Option<f64>,
    /// Hardware motion and environmental sensors from NDK `ASensorManager`.
    #[serde(default)]
    pub hardware_sensors: Vec<DeviceSensorInfo>,
    /// Vulkan physical GPU adapters probed via `libvulkan.so`.
    #[serde(default)]
    pub vulkan_gpus: Vec<AndroidVulkanGpu>,
    /// Android security posture summary.
    #[serde(default)]
    pub security: SecurityInfo,
    /// Detected GPU/NPU compute accelerators.
    #[serde(default)]
    pub accelerators: Vec<AcceleratorInfo>,
    /// Layer-3 routing and DNS config (when readable under SELinux).
    #[serde(default)]
    pub network_config: NetworkConfigInfo,
    /// Block-device I/O stats (when `/proc/diskstats` is readable).
    #[serde(default)]
    pub disk_io: Vec<DiskIoStats>,
}

/// Decodes Android `ro.opengles.version` integer (upper 16 bits major, lower 16 bits minor).
pub fn decode_opengles_version(raw: &str) -> Option<String> {
    let val = raw.trim().parse::<u32>().ok()?;
    let major = val >> 16;
    let minor = val & 0xFFFF;
    (major > 0).then(|| format!("{major}.{minor}"))
}

/// Parses an Android `/system/build.prop` file into a key-value map.
pub fn parse_build_prop(content: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, val)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let val = val.trim();
        if !key.is_empty() && !val.is_empty() {
            map.insert(key.to_owned(), val.to_owned());
        }
    }
    map
}

/// Builds [`AndroidExtInfo`] from a resolved property map, meminfo, and optional device tree.
pub fn from_properties(
    props: &BTreeMap<String, String>,
    meminfo: LinuxMeminfoExt,
    device_tree: Option<LinuxDeviceTreeInfo>,
) -> AndroidExtInfo {
    let get = |key: &str| props.get(key).cloned().filter(|v| !v.is_empty());
    let cpu_abilist = get("ro.product.cpu.abilist")
        .map(|raw| {
            raw.split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();

    let verified_boot_state = get("ro.boot.verifiedbootstate");
    let bootloader_locked = get("ro.boot.flash.locked").map(|v| v == "1" || v.eq_ignore_ascii_case("true"));
    let crypto_state = get("ro.crypto.state");
    let crypto_type = get("ro.crypto.type");
    let disk_encryption = match (crypto_state.as_deref(), crypto_type.as_deref()) {
        (Some("encrypted"), Some("file")) => Some("file-based".to_owned()),
        (Some("encrypted"), Some(t)) => Some(format!("encrypted:{t}")),
        (Some("encrypted"), None) => Some("encrypted".to_owned()),
        _ => None,
    };

    let security = SecurityInfo {
        uefi_boot: Some(false),
        secure_boot: bootloader_locked,
        tpm_present: None,
        tpm_version: None,
        tpm_vendor: None,
        disk_encryption,
        platform_integrity: Some("selinux:enforcing".to_owned()),
        secure_enclave_or_strongbox: None,
        biometrics: Vec::new(),
        verified_boot_state: verified_boot_state.clone(),
    };

    AndroidExtInfo {
        product_model: get("ro.product.model"),
        product_manufacturer: get("ro.product.manufacturer"),
        product_brand: get("ro.product.brand"),
        product_device: get("ro.product.device"),
        hardware: get("ro.hardware"),
        board_platform: get("ro.board.platform"),
        soc_manufacturer: get("ro.soc.manufacturer"),
        soc_model: get("ro.soc.model"),
        android_release: get("ro.build.version.release"),
        sdk_int: get("ro.build.version.sdk").and_then(|s| s.parse::<u32>().ok()),
        cpu_abilist,
        build_fingerprint: get("ro.build.fingerprint"),
        meminfo,
        device_tree,
        security_patch: get("ro.build.version.security_patch"),
        verified_boot_state,
        bootloader_locked,
        lcd_density_dpi: get("ro.sf.lcd_density").and_then(|s| s.parse::<u32>().ok()),
        dalvik_heap_growth_limit: get("dalvik.vm.heapgrowthlimit"),
        vulkan_hardware: get("ro.hardware.vulkan"),
        opengles_version: get("ro.opengles.version").and_then(|s| decode_opengles_version(&s)),
        crypto_state,
        crypto_type,
        treble_enabled: get("ro.treble.enabled").map(|v| v.eq_ignore_ascii_case("true")),
        first_api_level: get("ro.product.first_api_level").and_then(|s| s.parse::<u32>().ok()),
        thermal_state: None,
        thermal_headroom: None,
        hardware_sensors: Vec::new(),
        vulkan_gpus: Vec::new(),
        security,
        accelerators: Vec::new(),
        network_config: NetworkConfigInfo::default(),
        disk_io: Vec::new(),
    }
}

/// Collects Android-specific hardware metadata when compiled for Android; returns `None` elsewhere.
#[cfg(target_os = "android")]
pub fn collect_live() -> Option<AndroidExtInfo> {
    Some(android_native::collect())
}

/// Returns `None` on non-Android targets.
#[cfg(not(target_os = "android"))]
pub fn collect_live() -> Option<AndroidExtInfo> {
    None
}

#[cfg(target_os = "android")]
mod android_native {
    use std::collections::BTreeMap;
    use std::ffi::{CStr, CString, c_void};
    use std::path::Path;

    use super::{AndroidExtInfo, AndroidVulkanGpu, from_properties, parse_build_prop};
    use crate::common::{AcceleratorInfo, DeviceSensorInfo, pci_vendor_name};
    use crate::ext::linux::{collect_device_tree_at, parse_meminfo};
    use crate::ext::linux_deep::{collect_network_config_at, parse_proc_diskstats};
    use crate::fs_util::read_text;

    const PROP_VALUE_MAX: usize = 92;

    const KEYS: &[&str] = &[
        "ro.product.model",
        "ro.product.manufacturer",
        "ro.product.brand",
        "ro.product.device",
        "ro.hardware",
        "ro.board.platform",
        "ro.soc.manufacturer",
        "ro.soc.model",
        "ro.build.version.release",
        "ro.build.version.sdk",
        "ro.product.cpu.abilist",
        "ro.build.fingerprint",
        "ro.build.version.security_patch",
        "ro.boot.verifiedbootstate",
        "ro.boot.flash.locked",
        "ro.sf.lcd_density",
        "dalvik.vm.heapgrowthlimit",
        "ro.hardware.vulkan",
        "ro.opengles.version",
        "ro.crypto.state",
        "ro.crypto.type",
        "ro.treble.enabled",
        "ro.product.first_api_level",
    ];

    type PropCallback = unsafe extern "C" fn(
        cookie: *mut libc::c_void,
        name: *const libc::c_char,
        value: *const libc::c_char,
        serial: u32,
    );

    type SystemPropertyReadCallbackFn =
        unsafe extern "C" fn(pi: *const libc::c_void, callback: PropCallback, cookie: *mut libc::c_void);

    unsafe extern "C" {
        fn __system_property_find(name: *const libc::c_char) -> *const libc::c_void;
        fn __system_property_get(name: *const libc::c_char, value: *mut libc::c_char) -> libc::c_int;
    }

    unsafe extern "C" fn on_property_value(
        cookie: *mut libc::c_void,
        _name: *const libc::c_char,
        value: *const libc::c_char,
        _serial: u32,
    ) {
        if cookie.is_null() || value.is_null() {
            return;
        }
        let text = unsafe { CStr::from_ptr(value) }
            .to_string_lossy()
            .trim()
            .to_owned();
        if !text.is_empty() {
            let slot = unsafe { &mut *cookie.cast::<Option<String>>() };
            *slot = Some(text);
        }
    }

    fn get_system_property_callback(ckey: &CStr) -> Option<String> {
        let sym = unsafe { libc::dlsym(libc::RTLD_DEFAULT, c"__system_property_read_callback".as_ptr()) };
        if sym.is_null() {
            return None;
        }
        let pi = unsafe { __system_property_find(ckey.as_ptr()) };
        if pi.is_null() {
            return None;
        }
        let read_cb: SystemPropertyReadCallbackFn = unsafe { std::mem::transmute(sym) };
        let mut out: Option<String> = None;
        unsafe { read_cb(pi, on_property_value, (&mut out as *mut Option<String>).cast()) };
        out
    }

    fn get_system_property(key: &str) -> Option<String> {
        let ckey = CString::new(key).ok()?;
        if let Some(val) = get_system_property_callback(&ckey) {
            return Some(val);
        }
        let mut buf = [0u8; PROP_VALUE_MAX];
        let len = unsafe { __system_property_get(ckey.as_ptr(), buf.as_mut_ptr().cast()) };
        if len <= 0 {
            return None;
        }
        let len = (len as usize).min(buf.len() - 1);
        let text = String::from_utf8_lossy(&buf[..len]).trim().to_owned();
        if text.is_empty() { None } else { Some(text) }
    }

    fn sensor_type_name(code: i32) -> &'static str {
        match code {
            1 => "accelerometer",
            2 => "magnetometer",
            3 => "orientation",
            4 => "gyroscope",
            5 => "light",
            6 => "barometer",
            8 => "proximity",
            9 => "gravity",
            10 => "linear_acceleration",
            11 => "rotation_vector",
            12 => "relative_humidity",
            13 => "ambient_temperature",
            18 => "step_detector",
            19 => "step_counter",
            21 => "heart_rate",
            36 => "hinge_angle",
            _ => "other",
        }
    }

    /// Probes NDK `AThermalManager` (API 30+) and `ASensorManager` via `dlopen("libandroid.so")`.
    fn probe_ndk_thermal_and_sensors() -> (Option<String>, Option<f64>, Vec<DeviceSensorInfo>) {
        let lib = unsafe { libc::dlopen(c"libandroid.so".as_ptr(), libc::RTLD_LAZY) };
        if lib.is_null() {
            return (None, None, Vec::new());
        }

        // 1. AThermalManager (API 30+)
        let mut thermal_state = None;
        let mut thermal_headroom = None;
        unsafe {
            let acquire_sym = libc::dlsym(lib, c"AThermal_acquireManager".as_ptr());
            let status_sym = libc::dlsym(lib, c"AThermal_getCurrentThermalStatus".as_ptr());
            let release_sym = libc::dlsym(lib, c"AThermal_releaseManager".as_ptr());
            if !acquire_sym.is_null() && !status_sym.is_null() && !release_sym.is_null() {
                let acquire: unsafe extern "C" fn() -> *mut c_void = std::mem::transmute(acquire_sym);
                let get_status: unsafe extern "C" fn(*mut c_void) -> i32 = std::mem::transmute(status_sym);
                let release: unsafe extern "C" fn(*mut c_void) = std::mem::transmute(release_sym);
                let mgr = acquire();
                if !mgr.is_null() {
                    let st = get_status(mgr);
                    thermal_state = match st {
                        0 => Some("nominal".to_owned()),
                        1 => Some("light".to_owned()),
                        2 => Some("moderate".to_owned()),
                        3 => Some("severe".to_owned()),
                        4 => Some("critical".to_owned()),
                        5 => Some("emergency".to_owned()),
                        6 => Some("shutdown".to_owned()),
                        _ => None,
                    };
                    let headroom_sym = libc::dlsym(lib, c"AThermal_getThermalHeadroom".as_ptr());
                    if !headroom_sym.is_null() {
                        let get_headroom: unsafe extern "C" fn(*mut c_void, i32) -> f32 =
                            std::mem::transmute(headroom_sym);
                        let h = get_headroom(mgr, 10);
                        if h.is_finite() && h >= 0.0 {
                            thermal_headroom = Some(((f64::from(h)) * 1000.0).round() / 1000.0);
                        }
                    }
                    release(mgr);
                }
            }
        }

        // 2. ASensorManager sensor inventory (no runtime permissions required to enumerate sensors)
        let mut sensors = Vec::new();
        unsafe {
            let inst_sym = libc::dlsym(lib, c"ASensorManager_getInstance".as_ptr());
            let list_sym = libc::dlsym(lib, c"ASensorManager_getSensorList".as_ptr());
            let name_sym = libc::dlsym(lib, c"ASensor_getName".as_ptr());
            let vendor_sym = libc::dlsym(lib, c"ASensor_getVendor".as_ptr());
            let type_sym = libc::dlsym(lib, c"ASensor_getType".as_ptr());
            let res_sym = libc::dlsym(lib, c"ASensor_getResolution".as_ptr());
            let delay_sym = libc::dlsym(lib, c"ASensor_getMinDelay".as_ptr());

            if !inst_sym.is_null() && !list_sym.is_null() && !name_sym.is_null() && !type_sym.is_null() {
                let get_inst: unsafe extern "C" fn() -> *mut c_void = std::mem::transmute(inst_sym);
                let get_list: unsafe extern "C" fn(*mut c_void, *mut *const *const c_void) -> i32 =
                    std::mem::transmute(list_sym);
                let get_name: unsafe extern "C" fn(*const c_void) -> *const libc::c_char =
                    std::mem::transmute(name_sym);
                let get_type: unsafe extern "C" fn(*const c_void) -> i32 = std::mem::transmute(type_sym);

                let mgr = get_inst();
                if !mgr.is_null() {
                    let mut list_ptr: *const *const c_void = std::ptr::null();
                    let count = get_list(mgr, &mut list_ptr);
                    if count > 0 && !list_ptr.is_null() {
                        let slice = std::slice::from_raw_parts(list_ptr, (count as usize).min(128));
                        for &s in slice {
                            if s.is_null() {
                                continue;
                            }
                            let nptr = get_name(s);
                            let name = if nptr.is_null() {
                                "sensor".to_owned()
                            } else {
                                CStr::from_ptr(nptr).to_string_lossy().trim().to_owned()
                            };
                            let vendor = if !vendor_sym.is_null() {
                                let get_vendor: unsafe extern "C" fn(*const c_void) -> *const libc::c_char =
                                    std::mem::transmute(vendor_sym);
                                let vp = get_vendor(s);
                                (!vp.is_null())
                                    .then(|| CStr::from_ptr(vp).to_string_lossy().trim().to_owned())
                                    .filter(|v| !v.is_empty())
                            } else {
                                None
                            };
                            let resolution = if !res_sym.is_null() {
                                let get_res: unsafe extern "C" fn(*const c_void) -> f32 =
                                    std::mem::transmute(res_sym);
                                let r = f64::from(get_res(s));
                                r.is_finite().then_some(r)
                            } else {
                                None
                            };
                            let min_delay_us = if !delay_sym.is_null() {
                                let get_delay: unsafe extern "C" fn(*const c_void) -> i32 =
                                    std::mem::transmute(delay_sym);
                                u32::try_from(get_delay(s)).ok().filter(|&v| v > 0)
                            } else {
                                None
                            };
                            sensors.push(DeviceSensorInfo {
                                name,
                                sensor_type: sensor_type_name(get_type(s)).to_owned(),
                                vendor,
                                resolution,
                                min_delay_us,
                            });
                        }
                    }
                }
            }
        }

        unsafe { libc::dlclose(lib) };
        (thermal_state, thermal_headroom, sensors)
    }

    /// Probes Vulkan physical GPUs via `dlopen("libvulkan.so")` without JNI.
    fn probe_vulkan_gpus() -> Vec<AndroidVulkanGpu> {
        #[repr(C)]
        struct VkInstanceCreateInfo {
            s_type: u32,
            p_next: *const c_void,
            flags: u32,
            p_application_info: *const c_void,
            enabled_layer_count: u32,
            pp_enabled_layer_names: *const *const libc::c_char,
            enabled_extension_count: u32,
            pp_enabled_extension_names: *const *const libc::c_char,
        }

        #[repr(C)]
        struct VkPhysicalDeviceProperties {
            api_version: u32,
            driver_version: u32,
            vendor_id: u32,
            device_id: u32,
            device_type: u32,
            device_name: [libc::c_char; 256],
            pipeline_cache_uuid: [u8; 16],
            // Padding covering VkPhysicalDeviceLimits + VkPhysicalDeviceSparseProperties (>= 1024 bytes).
            _rest: [u8; 1024],
        }

        #[repr(C)]
        #[derive(Clone, Copy)]
        struct VkMemoryType {
            property_flags: u32,
            heap_index: u32,
        }

        #[repr(C)]
        #[derive(Clone, Copy)]
        struct VkMemoryHeap {
            size: u64,
            flags: u32,
            _pad: u32,
        }

        #[repr(C)]
        struct VkPhysicalDeviceMemoryProperties {
            memory_type_count: u32,
            memory_types: [VkMemoryType; 32],
            memory_heap_count: u32,
            _pad: u32,
            memory_heaps: [VkMemoryHeap; 16],
        }

        let lib = unsafe { libc::dlopen(c"libvulkan.so".as_ptr(), libc::RTLD_LAZY) };
        if lib.is_null() {
            return Vec::new();
        }
        let mut out = Vec::new();
        unsafe {
            let create_sym = libc::dlsym(lib, c"vkCreateInstance".as_ptr());
            let destroy_sym = libc::dlsym(lib, c"vkDestroyInstance".as_ptr());
            let enum_sym = libc::dlsym(lib, c"vkEnumeratePhysicalDevices".as_ptr());
            let props_sym = libc::dlsym(lib, c"vkGetPhysicalDeviceProperties".as_ptr());
            let mem_sym = libc::dlsym(lib, c"vkGetPhysicalDeviceMemoryProperties".as_ptr());
            if !create_sym.is_null()
                && !destroy_sym.is_null()
                && !enum_sym.is_null()
                && !props_sym.is_null()
                && !mem_sym.is_null()
            {
                let vk_create: unsafe extern "C" fn(
                    *const VkInstanceCreateInfo,
                    *const c_void,
                    *mut *mut c_void,
                ) -> i32 = std::mem::transmute(create_sym);
                let vk_destroy: unsafe extern "C" fn(*mut c_void, *const c_void) =
                    std::mem::transmute(destroy_sym);
                let vk_enum: unsafe extern "C" fn(*mut c_void, *mut u32, *mut *mut c_void) -> i32 =
                    std::mem::transmute(enum_sym);
                let vk_props: unsafe extern "C" fn(*mut c_void, *mut VkPhysicalDeviceProperties) =
                    std::mem::transmute(props_sym);
                let vk_mem: unsafe extern "C" fn(*mut c_void, *mut VkPhysicalDeviceMemoryProperties) =
                    std::mem::transmute(mem_sym);

                let ci = VkInstanceCreateInfo {
                    s_type: 1, // VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO
                    p_next: std::ptr::null(),
                    flags: 0,
                    p_application_info: std::ptr::null(),
                    enabled_layer_count: 0,
                    pp_enabled_layer_names: std::ptr::null(),
                    enabled_extension_count: 0,
                    pp_enabled_extension_names: std::ptr::null(),
                };
                let mut instance: *mut c_void = std::ptr::null_mut();
                if vk_create(&ci, std::ptr::null(), &mut instance) == 0 && !instance.is_null() {
                    let mut count: u32 = 0;
                    if vk_enum(instance, &mut count, std::ptr::null_mut()) == 0 && count > 0 {
                        let mut devs = vec![std::ptr::null_mut::<c_void>(); (count as usize).min(16)];
                        let mut actual = devs.len() as u32;
                        if vk_enum(instance, &mut actual, devs.as_mut_ptr()) == 0 {
                            for &dev in &devs[..(actual as usize).min(devs.len())] {
                                let mut props: VkPhysicalDeviceProperties = std::mem::zeroed();
                                vk_props(dev, &mut props);
                                let mut mem: VkPhysicalDeviceMemoryProperties = std::mem::zeroed();
                                vk_mem(dev, &mut mem);
                                let name = CStr::from_ptr(props.device_name.as_ptr())
                                    .to_string_lossy()
                                    .trim()
                                    .to_owned();
                                let major = (props.api_version >> 22) & 0x7F;
                                let minor = (props.api_version >> 12) & 0x3FF;
                                let patch = props.api_version & 0xFFF;
                                let device_type = match props.device_type {
                                    1 => "integrated",
                                    2 => "discrete",
                                    3 => "virtual",
                                    4 => "cpu",
                                    _ => "other",
                                }
                                .to_owned();
                                let mut vram = 0u64;
                                for h in &mem.memory_heaps[..(mem.memory_heap_count as usize).min(16)] {
                                    if (h.flags & 1) != 0 {
                                        vram = vram.saturating_add(h.size);
                                    }
                                }
                                out.push(AndroidVulkanGpu {
                                    name,
                                    vendor_id: props.vendor_id,
                                    device_id: props.device_id,
                                    api_version: format!("{major}.{minor}.{patch}"),
                                    device_type,
                                    vram_bytes: (vram > 0).then_some(vram),
                                });
                            }
                        }
                    }
                    vk_destroy(instance, std::ptr::null());
                }
            }
        }
        unsafe { libc::dlclose(lib) };
        out
    }

    pub(super) fn collect() -> AndroidExtInfo {
        let mut props = BTreeMap::new();
        for &key in KEYS {
            if let Some(val) = get_system_property(key) {
                props.insert(key.to_owned(), val);
            }
        }
        if props.is_empty()
            && let Some(raw) = read_text(Path::new("/system/build.prop"))
        {
            props = parse_build_prop(&raw);
        }

        let meminfo = read_text(Path::new("/proc/meminfo"))
            .map(|raw| parse_meminfo(&raw))
            .unwrap_or_default();
        let device_tree = collect_device_tree_at(Path::new("/proc/device-tree"));
        let mut ext = from_properties(&props, meminfo, device_tree);

        let (thermal_state, thermal_headroom, hardware_sensors) = probe_ndk_thermal_and_sensors();
        let vulkan_gpus = probe_vulkan_gpus();
        let root = Path::new("/");
        let network_config = collect_network_config_at(root);
        let disk_io = read_text(&root.join("proc/diskstats"))
            .map(|s| parse_proc_diskstats(&s))
            .unwrap_or_default();

        let mut accelerators = Vec::new();
        for gpu in &vulkan_gpus {
            accelerators.push(AcceleratorInfo {
                name: gpu.name.clone(),
                kind: "gpu_compute".to_owned(),
                vendor: pci_vendor_name(gpu.vendor_id).map(str::to_owned),
                driver: Some(format!("Vulkan {}", gpu.api_version)),
                device_path: None,
                unified_memory: Some(gpu.device_type == "integrated"),
                compute_backends: vec!["vulkan".to_owned()],
                memory_bytes: gpu.vram_bytes,
            });
        }

        ext.thermal_state = thermal_state;
        ext.thermal_headroom = thermal_headroom;
        ext.hardware_sensors = hardware_sensors;
        ext.vulkan_gpus = vulkan_gpus;
        ext.accelerators = accelerators;
        ext.network_config = network_config;
        ext.disk_io = disk_io;
        ext
    }
}
