//! macOS native framework telemetry probes (`IOKit`, `CoreFoundation`, `CoreGraphics`,
//! `SystemConfiguration`, `CoreAudio`, and Darwin `csr_get_active_config`).

#[cfg(feature = "nsh")]
use nsh_core::element::JsObject;
use serde::{Deserialize, Serialize};

/// Detailed battery telemetry queried from IOKit `AppleSmartBattery`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "nsh", derive(JsObject))]
pub struct MacosSmartBatteryInfo {
    /// Charge cycle count (`CycleCount`).
    pub cycle_count: Option<u32>,
    /// Factory design capacity in mAh (`DesignCapacity`).
    pub design_capacity_mah: Option<u32>,
    /// Last full charge capacity in mAh (`AppleRawMaxCapacity` / `MaxCapacity`).
    pub max_capacity_mah: Option<u32>,
    /// Current charge capacity in mAh (`AppleRawCurrentCapacity` / `CurrentCapacity`).
    pub current_capacity_mah: Option<u32>,
    /// Computed battery health percentage (`max_capacity / design_capacity * 100`).
    pub health_percent: Option<f64>,
    /// Terminal voltage in millivolts (`Voltage`).
    pub voltage_mv: Option<f64>,
    /// Instantaneous amperage in milliamperes (`InstantAmperage`, negative while discharging).
    pub amperage_ma: Option<f64>,
    /// Instantaneous power magnitude in milliwatts (`|V * I|`).
    pub power_mw: Option<f64>,
    /// Battery pack temperature in degrees Celsius (`Temperature / 100.0`).
    pub temperature_c: Option<f64>,
    /// Connected external charger wattage, if reported (`AdapterDetails.Watts`).
    pub adapter_watts: Option<u32>,
    /// Battery device model / name.
    pub device_name: Option<String>,
    /// Battery manufacturer name.
    pub manufacturer: Option<String>,
}

/// CoreGraphics live display geometry, physical dimensions, rotation, and refresh mode.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "nsh", derive(JsObject))]
pub struct MacosCgDisplayInfo {
    /// CoreGraphics display ID (`CGDirectDisplayID`).
    pub display_id: u32,
    /// Native pixel width.
    pub width_px: u32,
    /// Native pixel height.
    pub height_px: u32,
    /// Logical-to-physical scale factor (for example `2.0` on Retina).
    pub scale_factor: f64,
    /// Active vertical refresh rate in Hz, if reported.
    pub refresh_rate_hz: Option<f64>,
    /// Physical panel width in millimeters (`CGDisplayScreenSize`).
    pub physical_width_mm: Option<u32>,
    /// Physical panel height in millimeters (`CGDisplayScreenSize`).
    pub physical_height_mm: Option<u32>,
    /// Screen rotation angle in degrees (`CGDisplayRotation`).
    pub rotation_deg: u16,
    /// Logical desktop X origin.
    pub position_x: i32,
    /// Logical desktop Y origin.
    pub position_y: i32,
    /// Whether this is the primary display (`CGDisplayIsMain`).
    pub main_display: bool,
}

#[cfg(target_os = "macos")]
pub(crate) mod native {
    use std::collections::{BTreeMap, BTreeSet};
    use std::ffi::{CStr, CString, c_void};

    use super::{MacosCgDisplayInfo, MacosSmartBatteryInfo};
    use crate::common::{
        NetworkConfigInfo, PciDeviceSummary, PeripheralDeviceInfo, PeripheralsInfo, SecurityInfo,
        UsbDeviceSummary,
    };

    type CFTypeRef = *const c_void;
    type CFAllocatorRef = *const c_void;
    type CFStringRef = *const c_void;
    type CFDictionaryRef = *const c_void;
    type CFMutableDictionaryRef = *mut c_void;
    type CFArrayRef = *const c_void;
    type CFNumberRef = *const c_void;
    type CFDataRef = *const c_void;
    type CFIndex = isize;
    type CFStringEncoding = u32;
    type CFNumberType = isize;
    type MachPort = u32;
    type IoObject = u32;
    type IoIterator = u32;
    type IoRegistryEntry = u32;
    type KernReturn = i32;

    const K_CF_STRING_ENCODING_UTF8: CFStringEncoding = 0x0800_0100;
    const K_CF_NUMBER_SINT64_TYPE: CFNumberType = 4;
    const K_CF_NUMBER_SINT32_TYPE: CFNumberType = 3;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGPoint {
        x: f64,
        y: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGSize {
        width: f64,
        height: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGRect {
        origin: CGPoint,
        size: CGSize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct AudioObjectPropertyAddress {
        selector: u32,
        scope: u32,
        element: u32,
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(cf: CFTypeRef);
        fn CFGetTypeID(cf: CFTypeRef) -> usize;
        fn CFStringGetTypeID() -> usize;
        fn CFNumberGetTypeID() -> usize;
        fn CFDictionaryGetTypeID() -> usize;
        fn CFArrayGetTypeID() -> usize;
        fn CFDataGetTypeID() -> usize;
        fn CFStringCreateWithCString(
            alloc: CFAllocatorRef,
            c_str: *const libc::c_char,
            encoding: CFStringEncoding,
        ) -> CFStringRef;
        fn CFStringGetCString(
            the_string: CFStringRef,
            buffer: *mut libc::c_char,
            buffer_size: CFIndex,
            encoding: CFStringEncoding,
        ) -> bool;
        fn CFNumberGetValue(number: CFNumberRef, the_type: CFNumberType, value_ptr: *mut c_void) -> bool;
        fn CFDictionaryGetValue(the_dict: CFDictionaryRef, key: *const c_void) -> *const c_void;
        fn CFArrayGetCount(the_array: CFArrayRef) -> CFIndex;
        fn CFArrayGetValueAtIndex(the_array: CFArrayRef, idx: CFIndex) -> *const c_void;
        fn CFDataGetLength(the_data: CFDataRef) -> CFIndex;
        fn CFDataGetBytePtr(the_data: CFDataRef) -> *const u8;
    }

    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOServiceMatching(name: *const libc::c_char) -> CFMutableDictionaryRef;
        fn IOServiceGetMatchingServices(
            main_port: MachPort,
            matching: CFMutableDictionaryRef,
            existing: *mut IoIterator,
        ) -> KernReturn;
        fn IOIteratorNext(iterator: IoIterator) -> IoObject;
        fn IOObjectRelease(object: IoObject) -> KernReturn;
        fn IORegistryEntryCreateCFProperties(
            entry: IoRegistryEntry,
            properties: *mut CFMutableDictionaryRef,
            allocator: CFAllocatorRef,
            options: u32,
        ) -> KernReturn;
        fn IOPMGetThermalWarningLevel(thermal_level: *mut u32) -> KernReturn;
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGGetActiveDisplayList(
            max_displays: u32,
            active_displays: *mut u32,
            display_count: *mut u32,
        ) -> i32;
        fn CGDisplayIsMain(display: u32) -> bool;
        fn CGDisplayBounds(display: u32) -> CGRect;
        fn CGDisplayScreenSize(display: u32) -> CGSize;
        fn CGDisplayRotation(display: u32) -> f64;
        fn CGDisplayCopyDisplayMode(display: u32) -> CFTypeRef;
        fn CGDisplayModeGetPixelWidth(mode: CFTypeRef) -> usize;
        fn CGDisplayModeGetPixelHeight(mode: CFTypeRef) -> usize;
        fn CGDisplayModeGetRefreshRate(mode: CFTypeRef) -> f64;
    }

    #[link(name = "SystemConfiguration", kind = "framework")]
    unsafe extern "C" {
        fn SCNetworkInterfaceCopyAll() -> CFArrayRef;
        fn SCNetworkInterfaceGetBSDName(interface: CFTypeRef) -> CFStringRef;
        fn SCNetworkInterfaceGetInterfaceType(interface: CFTypeRef) -> CFStringRef;
        fn SCDynamicStoreCreate(
            allocator: CFAllocatorRef,
            name: CFStringRef,
            callout: *const c_void,
            context: *const c_void,
        ) -> CFTypeRef;
        fn SCDynamicStoreCopyValue(store: CFTypeRef, key: CFStringRef) -> CFTypeRef;
    }

    #[link(name = "CoreAudio", kind = "framework")]
    unsafe extern "C" {
        fn AudioObjectGetPropertyDataSize(
            in_object_id: u32,
            in_address: *const AudioObjectPropertyAddress,
            in_qualifier_data_size: u32,
            in_qualifier_data: *const c_void,
            out_data_size: *mut u32,
        ) -> i32;
        fn AudioObjectGetPropertyData(
            in_object_id: u32,
            in_address: *const AudioObjectPropertyAddress,
            in_qualifier_data_size: u32,
            in_qualifier_data: *const c_void,
            io_data_size: *mut u32,
            out_data: *mut c_void,
        ) -> i32;
    }

    unsafe extern "C" {
        fn csr_get_active_config(config: *mut u32) -> libc::c_int;
    }

    struct CfOwned(CFTypeRef);
    impl Drop for CfOwned {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CFRelease(self.0) };
            }
        }
    }

    fn cf_str(s: &str) -> Option<CfOwned> {
        let c = CString::new(s).ok()?;
        let ptr =
            unsafe { CFStringCreateWithCString(std::ptr::null(), c.as_ptr(), K_CF_STRING_ENCODING_UTF8) };
        (!ptr.is_null()).then_some(CfOwned(ptr))
    }

    fn cf_to_string(ptr: CFTypeRef) -> Option<String> {
        if ptr.is_null() || unsafe { CFGetTypeID(ptr) != CFStringGetTypeID() } {
            return None;
        }
        let mut buf = [0u8; 512];
        let ok = unsafe {
            CFStringGetCString(ptr, buf.as_mut_ptr().cast(), buf.len() as CFIndex, K_CF_STRING_ENCODING_UTF8)
        };
        if !ok {
            return None;
        }
        let text = unsafe { CStr::from_ptr(buf.as_ptr().cast()) }
            .to_string_lossy()
            .trim()
            .to_owned();
        (!text.is_empty()).then_some(text)
    }

    fn cf_to_i64(ptr: CFTypeRef) -> Option<i64> {
        if ptr.is_null() || unsafe { CFGetTypeID(ptr) != CFNumberGetTypeID() } {
            return None;
        }
        let mut v64: i64 = 0;
        if unsafe { CFNumberGetValue(ptr, K_CF_NUMBER_SINT64_TYPE, (&mut v64 as *mut i64).cast()) } {
            return Some(v64);
        }
        let mut v32: i32 = 0;
        if unsafe { CFNumberGetValue(ptr, K_CF_NUMBER_SINT32_TYPE, (&mut v32 as *mut i32).cast()) } {
            return Some(i64::from(v32));
        }
        None
    }

    fn cf_data_le_u32(ptr: CFTypeRef) -> Option<u32> {
        if ptr.is_null() || unsafe { CFGetTypeID(ptr) != CFDataGetTypeID() } {
            return None;
        }
        let len = unsafe { CFDataGetLength(ptr) };
        if len < 2 {
            return None;
        }
        let bytes = unsafe { std::slice::from_raw_parts(CFDataGetBytePtr(ptr), (len as usize).min(4)) };
        let mut padded = [0u8; 4];
        padded[..bytes.len()].copy_from_slice(bytes);
        Some(u32::from_le_bytes(padded))
    }

    fn dict_get(dict: CFDictionaryRef, key: &str) -> CFTypeRef {
        let Some(k) = cf_str(key) else {
            return std::ptr::null();
        };
        unsafe { CFDictionaryGetValue(dict, k.0) }
    }

    /// Queries detailed battery metrics from IOKit `AppleSmartBattery`.
    pub(crate) fn query_smart_battery() -> Option<MacosSmartBatteryInfo> {
        let cname = CString::new("AppleSmartBattery").ok()?;
        let matching = unsafe { IOServiceMatching(cname.as_ptr()) };
        if matching.is_null() {
            return None;
        }
        let mut iter: IoIterator = 0;
        // `IOServiceGetMatchingServices` consumes one reference to `matching`.
        if unsafe { IOServiceGetMatchingServices(0, matching, &mut iter) } != 0 {
            return None;
        }
        let service = unsafe { IOIteratorNext(iter) };
        unsafe { IOObjectRelease(iter) };
        if service == 0 {
            return None;
        }
        let mut props_raw: CFMutableDictionaryRef = std::ptr::null_mut();
        let kr = unsafe { IORegistryEntryCreateCFProperties(service, &mut props_raw, std::ptr::null(), 0) };
        unsafe { IOObjectRelease(service) };
        if kr != 0 || props_raw.is_null() {
            return None;
        }
        let props = CfOwned(props_raw.cast());

        let cycle_count = cf_to_i64(dict_get(props.0, "CycleCount")).and_then(|v| u32::try_from(v).ok());
        let design_capacity_mah =
            cf_to_i64(dict_get(props.0, "DesignCapacity")).and_then(|v| u32::try_from(v).ok());
        let max_capacity_mah = cf_to_i64(dict_get(props.0, "AppleRawMaxCapacity"))
            .or_else(|| cf_to_i64(dict_get(props.0, "MaxCapacity")))
            .and_then(|v| u32::try_from(v).ok());
        let current_capacity_mah = cf_to_i64(dict_get(props.0, "AppleRawCurrentCapacity"))
            .or_else(|| cf_to_i64(dict_get(props.0, "CurrentCapacity")))
            .and_then(|v| u32::try_from(v).ok());

        let health_percent = match (max_capacity_mah, design_capacity_mah) {
            (Some(max_c), Some(design_c)) if design_c > 0 => {
                Some(((f64::from(max_c) / f64::from(design_c)) * 100.0).min(120.0))
            },
            _ => None,
        };
        let voltage_mv = cf_to_i64(dict_get(props.0, "Voltage"))
            .filter(|&v| v > 0)
            .map(|v| v as f64);
        let amperage_ma = cf_to_i64(dict_get(props.0, "InstantAmperage"))
            .or_else(|| cf_to_i64(dict_get(props.0, "Amperage")))
            .map(|v| v as f64);
        let power_mw = match (voltage_mv, amperage_ma) {
            (Some(v_mv), Some(i_ma)) => Some((v_mv / 1000.0) * i_ma.abs()),
            _ => None,
        };
        let temperature_c = cf_to_i64(dict_get(props.0, "Temperature"))
            .filter(|&v| v > 0 && v < 15_000)
            .map(|v| v as f64 / 100.0);

        let adapter_dict = dict_get(props.0, "AdapterDetails");
        let adapter_watts =
            if !adapter_dict.is_null() && unsafe { CFGetTypeID(adapter_dict) == CFDictionaryGetTypeID() } {
                cf_to_i64(dict_get(adapter_dict, "Watts")).and_then(|v| u32::try_from(v).ok())
            } else {
                None
            };

        let device_name = cf_to_string(dict_get(props.0, "DeviceName"));
        let manufacturer = cf_to_string(dict_get(props.0, "Manufacturer"));

        Some(MacosSmartBatteryInfo {
            cycle_count,
            design_capacity_mah,
            max_capacity_mah,
            current_capacity_mah,
            health_percent,
            voltage_mv,
            amperage_ma,
            power_mw,
            temperature_c,
            adapter_watts,
            device_name,
            manufacturer,
        })
    }

    /// Queries CoreGraphics active displays (pixel geometry, physical mm, rotation, scale, refresh rate).
    pub(crate) fn query_cg_displays() -> Vec<MacosCgDisplayInfo> {
        let mut ids = [0u32; 32];
        let mut count: u32 = 0;
        if unsafe { CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut count) } != 0 {
            return Vec::new();
        }
        let mut out = Vec::new();
        for &id in &ids[..(count as usize).min(ids.len())] {
            let bounds = unsafe { CGDisplayBounds(id) };
            let phys = unsafe { CGDisplayScreenSize(id) };
            let rot = unsafe { CGDisplayRotation(id) };
            let main_display = unsafe { CGDisplayIsMain(id) };
            let mode_ptr = unsafe { CGDisplayCopyDisplayMode(id) };
            let (width_px, height_px, refresh_rate_hz) = if !mode_ptr.is_null() {
                let mode = CfOwned(mode_ptr);
                let pw = unsafe { CGDisplayModeGetPixelWidth(mode.0) } as u32;
                let ph = unsafe { CGDisplayModeGetPixelHeight(mode.0) } as u32;
                let hz = unsafe { CGDisplayModeGetRefreshRate(mode.0) };
                (pw, ph, (hz.is_finite() && hz > 1.0).then_some(hz))
            } else {
                (bounds.size.width.max(0.0) as u32, bounds.size.height.max(0.0) as u32, None)
            };
            let scale_factor = if bounds.size.width > 0.0 && width_px > 0 {
                ((f64::from(width_px) / bounds.size.width) * 100.0).round() / 100.0
            } else {
                1.0
            };
            let physical_width_mm =
                (phys.width > 10.0 && phys.width < 10_000.0).then_some(phys.width.round() as u32);
            let physical_height_mm =
                (phys.height > 10.0 && phys.height < 10_000.0).then_some(phys.height.round() as u32);
            out.push(MacosCgDisplayInfo {
                display_id: id,
                width_px,
                height_px,
                scale_factor,
                refresh_rate_hz,
                physical_width_mm,
                physical_height_mm,
                rotation_deg: ((rot.rem_euclid(360.0)).round() as u16) % 360,
                position_x: bounds.origin.x.round() as i32,
                position_y: bounds.origin.y.round() as i32,
                main_display,
            });
        }
        out
    }

    /// Maps BSD interface names (`en0`, `en5`, ...) to SystemConfiguration interface types (`"IEEE80211"`, `"Ethernet"`, ...).
    pub(crate) fn query_sc_interface_types() -> BTreeMap<String, String> {
        let mut map = BTreeMap::new();
        let arr_raw = unsafe { SCNetworkInterfaceCopyAll() };
        if arr_raw.is_null() {
            return map;
        }
        let arr = CfOwned(arr_raw);
        let count = unsafe { CFArrayGetCount(arr.0) };
        for i in 0..count {
            let iface = unsafe { CFArrayGetValueAtIndex(arr.0, i) };
            if iface.is_null() {
                continue;
            }
            if let (Some(bsd), Some(kind)) = (
                cf_to_string(unsafe { SCNetworkInterfaceGetBSDName(iface) }),
                cf_to_string(unsafe { SCNetworkInterfaceGetInterfaceType(iface) }),
            ) {
                map.insert(bsd, kind);
            }
        }
        map
    }

    /// Queries macOS primary interface, default router, and DNS servers via `SCDynamicStore`.
    pub(crate) fn query_sc_network_config() -> NetworkConfigInfo {
        let Some(store_name) = cf_str("nsh-hwinfo") else {
            return NetworkConfigInfo::default();
        };
        let store_raw = unsafe {
            SCDynamicStoreCreate(std::ptr::null(), store_name.0, std::ptr::null(), std::ptr::null())
        };
        if store_raw.is_null() {
            return NetworkConfigInfo::default();
        }
        let store = CfOwned(store_raw);

        let mut primary_interface = None;
        let mut default_gateways = Vec::new();
        if let Some(ipv4_key) = cf_str("State:/Network/Global/IPv4") {
            let val_raw = unsafe { SCDynamicStoreCopyValue(store.0, ipv4_key.0) };
            if !val_raw.is_null() {
                let dict = CfOwned(val_raw);
                if unsafe { CFGetTypeID(dict.0) == CFDictionaryGetTypeID() } {
                    primary_interface = cf_to_string(dict_get(dict.0, "PrimaryInterface"));
                    if let Some(router) = cf_to_string(dict_get(dict.0, "Router")) {
                        default_gateways.push(router);
                    }
                }
            }
        }

        let mut dns_servers = Vec::new();
        let mut search_domains = Vec::new();
        if let Some(dns_key) = cf_str("State:/Network/Global/DNS") {
            let val_raw = unsafe { SCDynamicStoreCopyValue(store.0, dns_key.0) };
            if !val_raw.is_null() {
                let dict = CfOwned(val_raw);
                if unsafe { CFGetTypeID(dict.0) == CFDictionaryGetTypeID() } {
                    let servers = dict_get(dict.0, "ServerAddresses");
                    if !servers.is_null() && unsafe { CFGetTypeID(servers) == CFArrayGetTypeID() } {
                        let n = unsafe { CFArrayGetCount(servers) };
                        for i in 0..n {
                            if let Some(ip) = cf_to_string(unsafe { CFArrayGetValueAtIndex(servers, i) })
                                && !dns_servers.contains(&ip)
                            {
                                dns_servers.push(ip);
                            }
                        }
                    }
                    let domains = dict_get(dict.0, "SearchDomains");
                    if !domains.is_null() && unsafe { CFGetTypeID(domains) == CFArrayGetTypeID() } {
                        let n = unsafe { CFArrayGetCount(domains) };
                        for i in 0..n {
                            if let Some(d) = cf_to_string(unsafe { CFArrayGetValueAtIndex(domains, i) })
                                && !search_domains.contains(&d)
                            {
                                search_domains.push(d);
                            }
                        }
                    }
                }
            }
        }

        NetworkConfigInfo {
            primary_interface,
            default_gateways,
            dns_servers,
            search_domains,
            wifi_links: Vec::new(),
        }
    }

    /// Enumerates macOS USB, PCI, and CoreAudio peripherals.
    pub(crate) fn query_peripherals() -> PeripheralsInfo {
        PeripheralsInfo {
            usb: query_iokit_usb(),
            pci: query_iokit_pci(),
            audio: query_coreaudio_devices(),
            ..Default::default()
        }
    }

    fn query_iokit_usb() -> Vec<UsbDeviceSummary> {
        let mut out = Vec::new();
        let mut seen = BTreeSet::new();
        let Ok(cname) = CString::new("IOUSBHostDevice") else {
            return out;
        };
        let matching = unsafe { IOServiceMatching(cname.as_ptr()) };
        if matching.is_null() {
            return out;
        }
        let mut iter: IoIterator = 0;
        if unsafe { IOServiceGetMatchingServices(0, matching, &mut iter) } != 0 {
            return out;
        }
        loop {
            let service = unsafe { IOIteratorNext(iter) };
            if service == 0 {
                break;
            }
            let mut props_raw: CFMutableDictionaryRef = std::ptr::null_mut();
            let kr =
                unsafe { IORegistryEntryCreateCFProperties(service, &mut props_raw, std::ptr::null(), 0) };
            unsafe { IOObjectRelease(service) };
            if kr != 0 || props_raw.is_null() {
                continue;
            }
            let props = CfOwned(props_raw.cast());
            let Some(vid) = cf_to_i64(dict_get(props.0, "idVendor")).and_then(|v| u16::try_from(v).ok())
            else {
                continue;
            };
            let Some(pid) = cf_to_i64(dict_get(props.0, "idProduct")).and_then(|v| u16::try_from(v).ok())
            else {
                continue;
            };
            let product = cf_to_string(dict_get(props.0, "USB Product Name"))
                .or_else(|| cf_to_string(dict_get(props.0, "kUSBProductString")));
            let manufacturer = cf_to_string(dict_get(props.0, "USB Vendor Name"))
                .or_else(|| cf_to_string(dict_get(props.0, "kUSBVendorString")));
            let device_class = cf_to_i64(dict_get(props.0, "bDeviceClass"))
                .and_then(|v| u16::try_from(v).ok())
                .unwrap_or(0);
            let speed = cf_to_i64(dict_get(props.0, "USBSpeed")).map(|code| match code {
                0 => "1.5".to_owned(),
                1 => "12".to_owned(),
                2 => "480".to_owned(),
                3 => "5000".to_owned(),
                4 => "10000".to_owned(),
                5 => "20000".to_owned(),
                _ => code.to_string(),
            });
            let addr = cf_to_i64(dict_get(props.0, "USB Address"))
                .and_then(|v| u16::try_from(v).ok())
                .unwrap_or(0);
            if seen.insert((vid, pid, addr, product.clone().unwrap_or_default())) {
                out.push(UsbDeviceSummary {
                    bus: 0,
                    device: addr,
                    vendor_id: vid,
                    product_id: pid,
                    manufacturer,
                    product,
                    speed,
                    device_class,
                });
            }
            if out.len() >= 128 {
                break;
            }
        }
        unsafe { IOObjectRelease(iter) };
        out
    }

    fn query_iokit_pci() -> Vec<PciDeviceSummary> {
        let mut out = Vec::new();
        let Ok(cname) = CString::new("IOPCIDevice") else {
            return out;
        };
        let matching = unsafe { IOServiceMatching(cname.as_ptr()) };
        if matching.is_null() {
            return out;
        }
        let mut iter: IoIterator = 0;
        if unsafe { IOServiceGetMatchingServices(0, matching, &mut iter) } != 0 {
            return out;
        }
        let mut idx = 0u32;
        loop {
            let service = unsafe { IOIteratorNext(iter) };
            if service == 0 {
                break;
            }
            let mut props_raw: CFMutableDictionaryRef = std::ptr::null_mut();
            let kr =
                unsafe { IORegistryEntryCreateCFProperties(service, &mut props_raw, std::ptr::null(), 0) };
            unsafe { IOObjectRelease(service) };
            if kr != 0 || props_raw.is_null() {
                continue;
            }
            let props = CfOwned(props_raw.cast());
            let Some(vendor_id) = cf_data_le_u32(dict_get(props.0, "vendor-id")) else {
                continue;
            };
            let Some(device_id) = cf_data_le_u32(dict_get(props.0, "device-id")) else {
                continue;
            };
            let class_code = cf_data_le_u32(dict_get(props.0, "class-code")).unwrap_or(0);
            let description = cf_to_string(dict_get(props.0, "IOName"))
                .or_else(|| cf_to_string(dict_get(props.0, "model")));
            let address = cf_to_string(dict_get(props.0, "pcidebug")).unwrap_or_else(|| format!("pci#{idx}"));
            idx += 1;
            out.push(PciDeviceSummary {
                address,
                vendor_id,
                device_id,
                class_code,
                driver: None,
                description,
            });
            if out.len() >= 128 {
                break;
            }
        }
        unsafe { IOObjectRelease(iter) };
        out
    }

    fn query_coreaudio_devices() -> Vec<PeripheralDeviceInfo> {
        const K_AUDIO_OBJECT_SYSTEM_OBJECT: u32 = 1;
        const K_AUDIO_HARDWARE_PROPERTY_DEVICES: u32 = u32::from_be_bytes(*b"dev#");
        const K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL: u32 = u32::from_be_bytes(*b"glob");
        const K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN: u32 = 0;
        const K_AUDIO_DEVICE_PROPERTY_DEVICE_NAME_CFSTRING: u32 = u32::from_be_bytes(*b"lnam");

        let addr = AudioObjectPropertyAddress {
            selector: K_AUDIO_HARDWARE_PROPERTY_DEVICES,
            scope: K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL,
            element: K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN,
        };
        let mut data_size: u32 = 0;
        if unsafe {
            AudioObjectGetPropertyDataSize(
                K_AUDIO_OBJECT_SYSTEM_OBJECT,
                &addr,
                0,
                std::ptr::null(),
                &mut data_size,
            )
        } != 0
            || data_size == 0
        {
            return Vec::new();
        }
        let count = (data_size as usize) / std::mem::size_of::<u32>();
        let mut device_ids = vec![0u32; count.min(64)];
        let mut io_size = (device_ids.len() * std::mem::size_of::<u32>()) as u32;
        if unsafe {
            AudioObjectGetPropertyData(
                K_AUDIO_OBJECT_SYSTEM_OBJECT,
                &addr,
                0,
                std::ptr::null(),
                &mut io_size,
                device_ids.as_mut_ptr().cast(),
            )
        } != 0
        {
            return Vec::new();
        }

        let name_addr = AudioObjectPropertyAddress {
            selector: K_AUDIO_DEVICE_PROPERTY_DEVICE_NAME_CFSTRING,
            scope: K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL,
            element: K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN,
        };
        let mut out = Vec::new();
        for &dev_id in &device_ids[..((io_size as usize) / std::mem::size_of::<u32>())] {
            let mut cf_name: CFStringRef = std::ptr::null();
            let mut name_size = std::mem::size_of::<CFStringRef>() as u32;
            if unsafe {
                AudioObjectGetPropertyData(
                    dev_id,
                    &name_addr,
                    0,
                    std::ptr::null(),
                    &mut name_size,
                    (&mut cf_name as *mut CFStringRef).cast(),
                )
            } == 0
                && !cf_name.is_null()
            {
                let owned = CfOwned(cf_name);
                if let Some(name) = cf_to_string(owned.0) {
                    out.push(PeripheralDeviceInfo {
                        name,
                        category: "audio".to_owned(),
                        bus: Some("coreaudio".to_owned()),
                        path: Some(format!("coreaudio:{dev_id}")),
                    });
                }
            }
        }
        out
    }

    /// Queries macOS thermal warning state via `IOPMGetThermalWarningLevel`.
    pub(crate) fn query_thermal_state() -> Option<String> {
        let mut level: u32 = 0;
        if unsafe { IOPMGetThermalWarningLevel(&mut level) } != 0 {
            return None;
        }
        let label = match level {
            0 => "nominal",
            1..=5 => "fair",
            6..=10 => "serious",
            _ => "critical",
        };
        Some(label.to_owned())
    }

    /// Queries macOS SIP and Secure Enclave security posture.
    pub(crate) fn query_security(is_apple_silicon: bool) -> SecurityInfo {
        let mut csr_cfg: u32 = 0;
        let platform_integrity = if unsafe { csr_get_active_config(&mut csr_cfg) } == 0 {
            if csr_cfg == 0 {
                Some("sip:enabled".to_owned())
            } else {
                Some(format!("sip:custom(0x{csr_cfg:x})"))
            }
        } else {
            None
        };

        SecurityInfo {
            uefi_boot: Some(!is_apple_silicon),
            secure_boot: is_apple_silicon.then_some(true),
            tpm_present: Some(false),
            tpm_version: None,
            tpm_vendor: None,
            disk_encryption: None,
            platform_integrity,
            secure_enclave_or_strongbox: Some(is_apple_silicon),
            biometrics: Vec::new(),
            verified_boot_state: is_apple_silicon.then(|| "apple-secure-boot".to_owned()),
        }
    }
}
