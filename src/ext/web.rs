//! Web / WebAssembly environment metadata with graceful degradation on `wasm32` targets.

#![forbid(unsafe_code)]

#[cfg(feature = "nsh")]
use nsh_core::element::JsObject;
use serde::{Deserialize, Serialize};

/// Web / WASM-specific native extension payload.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "nsh", derive(JsObject))]
pub struct WebExtInfo {
    /// Target architecture (`"wasm32"` or `"wasm64"`).
    pub arch: String,
    /// Native pointer width in bits (`32` or `64`).
    pub pointer_width: u16,
    /// Target byte order (`"little"` or `"big"`).
    pub endianness: String,
    /// Whether compiled for a WebAssembly target (`cfg!(target_family = "wasm")`).
    pub is_wasm: bool,
    /// Optional host-injected `navigator.userAgent` string.
    pub user_agent: Option<String>,
    /// Optional host-injected `navigator.platform` string.
    pub navigator_platform: Option<String>,
    /// Optional host-injected `navigator.hardwareConcurrency` thread count.
    pub hardware_concurrency: Option<u32>,
    /// Optional host-injected `navigator.deviceMemory` estimate in GiB.
    pub device_memory_gb: Option<f64>,
    /// Optional host-injected WebGL `UNMASKED_VENDOR_WEBGL` string.
    pub webgl_vendor: Option<String>,
    /// Optional host-injected WebGL `UNMASKED_RENDERER_WEBGL` string.
    pub webgl_renderer: Option<String>,
    /// Optional host-injected WebGPU adapter vendor (`navigator.gpu`).
    #[serde(default)]
    pub webgpu_vendor: Option<String>,
    /// Optional host-injected WebGPU adapter architecture.
    #[serde(default)]
    pub webgpu_architecture: Option<String>,
    /// Optional host-injected WebGPU adapter device/description.
    #[serde(default)]
    pub webgpu_description: Option<String>,
    /// Optional host-injected browser locale list (`navigator.languages`).
    #[serde(default)]
    pub languages: Vec<String>,
    /// Optional host-injected IANA timezone (`Intl.DateTimeFormat().resolvedOptions().timeZone`).
    #[serde(default)]
    pub timezone: Option<String>,
    /// Optional host-injected touch points (`navigator.maxTouchPoints`).
    #[serde(default)]
    pub max_touch_points: Option<u32>,
    /// Optional host-injected `screen.width`.
    #[serde(default)]
    pub screen_width: Option<u32>,
    /// Optional host-injected `screen.height`.
    #[serde(default)]
    pub screen_height: Option<u32>,
    /// Optional host-injected `screen.colorDepth`.
    #[serde(default)]
    pub color_depth: Option<u16>,
    /// Optional host-injected `window.devicePixelRatio`.
    #[serde(default)]
    pub device_pixel_ratio: Option<f64>,
    /// Optional host-injected display color gamut (`"srgb"`, `"p3"`, `"rec2020"`).
    #[serde(default)]
    pub color_gamut: Option<String>,
    /// Optional host-injected HDR capability (`matchMedia("(dynamic-range: high)")`).
    #[serde(default)]
    pub hdr_supported: Option<bool>,
    /// Optional host-injected `prefers-color-scheme` (`"dark"` / `"light"`).
    #[serde(default)]
    pub prefers_color_scheme: Option<String>,
    /// Optional host-injected `prefers-reduced-motion`.
    #[serde(default)]
    pub prefers_reduced_motion: Option<bool>,
    /// Optional host-injected `navigator.storage.estimate().quota` in bytes.
    #[serde(default)]
    pub storage_quota_bytes: Option<u64>,
    /// Optional host-injected `navigator.storage.estimate().usage` in bytes.
    #[serde(default)]
    pub storage_usage_bytes: Option<u64>,
    /// Optional host-injected `navigator.connection.effectiveType` (`"4g"`, `"3g"`, ...).
    #[serde(default)]
    pub connection_effective_type: Option<String>,
    /// Optional host-injected `navigator.connection.downlink` in Mbps.
    #[serde(default)]
    pub connection_downlink_mbps: Option<f64>,
    /// Optional host-injected `navigator.connection.rtt` in milliseconds.
    #[serde(default)]
    pub connection_rtt_ms: Option<u32>,
    /// Optional host-injected `navigator.connection.saveData`.
    #[serde(default)]
    pub connection_save_data: Option<bool>,
    /// Optional host-injected `navigator.getBattery().charging`.
    #[serde(default)]
    pub battery_charging: Option<bool>,
    /// Optional host-injected `navigator.getBattery().level` (`0.0..=1.0`).
    #[serde(default)]
    pub battery_level: Option<f64>,
    /// Whether this WASM build enables `simd128`.
    #[serde(default)]
    pub wasm_simd128: bool,
    /// Whether this WASM build enables `atomics` (SharedArrayBuffer threads).
    #[serde(default)]
    pub wasm_threads: bool,
    /// Whether this WASM build enables `bulk-memory`.
    #[serde(default)]
    pub wasm_bulk_memory: bool,
    /// Optional host-injected `window.crossOriginIsolated`.
    #[serde(default)]
    pub cross_origin_isolated: Option<bool>,
    /// Optional host-injected User-Agent Client Hints brands (`navigator.userAgentData.brands`).
    #[serde(default)]
    pub user_agent_brands: Vec<String>,
}

/// Builds a [`WebExtInfo`] descriptor for the current build target.
pub fn current_target_info() -> WebExtInfo {
    WebExtInfo {
        arch: std::env::consts::ARCH.to_owned(),
        pointer_width: if cfg!(target_pointer_width = "64") { 64 } else { 32 },
        endianness: if cfg!(target_endian = "big") {
            "big".to_owned()
        } else {
            "little".to_owned()
        },
        is_wasm: cfg!(target_family = "wasm"),
        wasm_simd128: cfg!(target_feature = "simd128"),
        wasm_threads: cfg!(target_feature = "atomics"),
        wasm_bulk_memory: cfg!(target_feature = "bulk-memory"),
        ..Default::default()
    }
}

/// Collects Web/WASM metadata when compiled for `target_family = "wasm"`; returns `None` elsewhere.
#[cfg(target_family = "wasm")]
pub fn collect_live() -> Option<WebExtInfo> {
    Some(current_target_info())
}

/// Returns `None` on non-WASM targets.
#[cfg(not(target_family = "wasm"))]
pub fn collect_live() -> Option<WebExtInfo> {
    None
}
