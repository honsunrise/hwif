//! Pure-Rust EDID (Extended Display Identification Data, v1.3/v1.4 + CTA-861 HDR) parser.

#![forbid(unsafe_code)]

#[cfg(feature = "nsh")]
use nsh_core::element::JsObject;
use serde::{Deserialize, Serialize};

const EDID_HEADER: [u8; 8] = [0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00];

/// Decoded monitor metadata from a raw 128-byte (or extended) EDID binary block.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "nsh", derive(JsObject))]
pub struct EdidInfo {
    /// 3-letter PNP manufacturer ID (for example `"DEL"`, `"SAM"`, `"APP"`, `"LEN"`).
    pub manufacturer_id: Option<String>,
    /// 16-bit manufacturer product code.
    pub product_code: Option<u16>,
    /// 32-bit numeric serial number from the base header, when non-zero.
    pub serial_number: Option<u32>,
    /// Manufacture week (`1..=54`), if encoded.
    pub manufacture_week: Option<u16>,
    /// Manufacture year (for example `2024`).
    pub manufacture_year: Option<u16>,
    /// EDID structure version string (for example `"1.4"`).
    pub edid_version: String,
    /// Bits per color channel (`6`, `8`, `10`, `12`, `14`, `16`) for digital displays in EDID 1.4+.
    pub bit_depth: Option<u16>,
    /// Physical active display width in millimeters.
    pub physical_width_mm: Option<u32>,
    /// Physical active display height in millimeters.
    pub physical_height_mm: Option<u32>,
    /// Preferred mode horizontal resolution in pixels from DTD #1.
    pub preferred_width_px: Option<u32>,
    /// Preferred mode vertical resolution in pixels from DTD #1.
    pub preferred_height_px: Option<u32>,
    /// Preferred mode vertical refresh rate in Hz from DTD #1.
    pub preferred_refresh_hz: Option<f64>,
    /// Monitor display name string from descriptor tag `0xFC`.
    pub model_name: Option<String>,
    /// Monitor ASCII serial string from descriptor tag `0xFF`.
    pub serial_string: Option<String>,
    /// Whether a CTA-861 HDR Static Metadata Data Block was found in extension blocks.
    pub hdr_supported: bool,
}

/// Parses a raw EDID byte buffer (minimum 128 bytes) into [`EdidInfo`].
///
/// Returns `None` if the buffer is shorter than 128 bytes, lacks the standard EDID magic
/// header, or fails the block-0 checksum.
pub fn parse_edid(raw: &[u8]) -> Option<EdidInfo> {
    if raw.len() < 128 || raw[..8] != EDID_HEADER {
        return None;
    }
    let checksum: u8 = raw[..128].iter().fold(0u8, |acc, &b| acc.wrapping_add(b));
    if checksum != 0 {
        return None;
    }

    let mfg_raw = u16::from_be_bytes([raw[8], raw[9]]);
    let manufacturer_id = decode_pnp_id(mfg_raw);
    let product_code = Some(u16::from_le_bytes([raw[10], raw[11]]));
    let serial_raw = u32::from_le_bytes([raw[12], raw[13], raw[14], raw[15]]);
    let serial_number = (serial_raw != 0).then_some(serial_raw);

    let week_byte = raw[16];
    let manufacture_week = (1..=54).contains(&week_byte).then_some(u16::from(week_byte));
    let manufacture_year = Some(1990u16.saturating_add(u16::from(raw[17])));

    let ver_major = raw[18];
    let ver_minor = raw[19];
    let edid_version = format!("{ver_major}.{ver_minor}");

    let bit_depth = if ver_major == 1 && ver_minor >= 4 && (raw[20] & 0x80) != 0 {
        match (raw[20] >> 4) & 0x07 {
            1 => Some(6),
            2 => Some(8),
            3 => Some(10),
            4 => Some(12),
            5 => Some(14),
            6 => Some(16),
            _ => None,
        }
    } else {
        None
    };

    // Base header stores dimensions in centimeters when both bytes are non-zero.
    let mut physical_width_mm = (raw[21] > 0 && raw[22] > 0).then_some(u32::from(raw[21]) * 10);
    let mut physical_height_mm = (raw[21] > 0 && raw[22] > 0).then_some(u32::from(raw[22]) * 10);

    let mut preferred_width_px = None;
    let mut preferred_height_px = None;
    let mut preferred_refresh_hz = None;
    let mut model_name = None;
    let mut serial_string = None;

    for slot in 0..4 {
        let base = 54 + slot * 18;
        let desc = &raw[base..base + 18];
        let pixel_clock_10khz = u16::from_le_bytes([desc[0], desc[1]]);
        if pixel_clock_10khz != 0 {
            if preferred_width_px.is_none() {
                let h_active = u32::from(desc[2]) | (u32::from(desc[4] & 0xF0) << 4);
                let h_blank = u32::from(desc[3]) | (u32::from(desc[4] & 0x0F) << 8);
                let v_active = u32::from(desc[5]) | (u32::from(desc[7] & 0xF0) << 4);
                let v_blank = u32::from(desc[6]) | (u32::from(desc[7] & 0x0F) << 8);
                if h_active > 0 && v_active > 0 {
                    preferred_width_px = Some(h_active);
                    preferred_height_px = Some(v_active);
                    let total_pixels = (h_active + h_blank).saturating_mul(v_active + v_blank);
                    if total_pixels > 0 {
                        let hz = (f64::from(pixel_clock_10khz) * 10_000.0) / f64::from(total_pixels);
                        if hz.is_finite() && hz > 1.0 && hz < 1000.0 {
                            preferred_refresh_hz = Some((hz * 100.0).round() / 100.0);
                        }
                    }
                }
                let w_mm = u32::from(desc[12]) | (u32::from(desc[14] & 0xF0) << 4);
                let h_mm = u32::from(desc[13]) | (u32::from(desc[14] & 0x0F) << 8);
                if w_mm > 0 && h_mm > 0 {
                    physical_width_mm = Some(w_mm);
                    physical_height_mm = Some(h_mm);
                }
            }
        } else if desc[2] == 0 {
            match desc[3] {
                0xFC if model_name.is_none() => {
                    model_name = parse_edid_text(&desc[5..18]);
                },
                0xFF if serial_string.is_none() => {
                    serial_string = parse_edid_text(&desc[5..18]);
                },
                _ => {},
            }
        }
    }

    let hdr_supported = scan_cta_hdr_support(raw);

    Some(EdidInfo {
        manufacturer_id,
        product_code,
        serial_number,
        manufacture_week,
        manufacture_year,
        edid_version,
        bit_depth,
        physical_width_mm,
        physical_height_mm,
        preferred_width_px,
        preferred_height_px,
        preferred_refresh_hz,
        model_name,
        serial_string,
        hdr_supported,
    })
}

fn decode_pnp_id(raw: u16) -> Option<String> {
    let c1 = ((raw >> 10) & 0x1F) as u8;
    let c2 = ((raw >> 5) & 0x1F) as u8;
    let c3 = (raw & 0x1F) as u8;
    if !(1..=26).contains(&c1) || !(1..=26).contains(&c2) || !(1..=26).contains(&c3) {
        return None;
    }
    let bytes = [b'@' + c1, b'@' + c2, b'@' + c3];
    String::from_utf8(bytes.to_vec()).ok()
}

fn parse_edid_text(bytes: &[u8]) -> Option<String> {
    let end = bytes
        .iter()
        .position(|&b| b == 0x0A || b == 0x00)
        .unwrap_or(bytes.len());
    let text = String::from_utf8_lossy(&bytes[..end]).trim().to_owned();
    if text.is_empty() { None } else { Some(text) }
}

fn scan_cta_hdr_support(raw: &[u8]) -> bool {
    let ext_blocks = usize::from(raw[126]);
    for block_idx in 0..ext_blocks {
        let offset = 128 + block_idx * 128;
        let Some(block) = raw.get(offset..offset + 128) else {
            break;
        };
        let sum: u8 = block.iter().fold(0u8, |acc, &b| acc.wrapping_add(b));
        if sum != 0 || block[0] != 0x02 {
            continue;
        }
        let dtd_start = usize::from(block[2]);
        if !(4..=127).contains(&dtd_start) {
            continue;
        }
        let mut cursor = 4usize;
        while cursor < dtd_start {
            let header = block[cursor];
            let tag = (header >> 5) & 0x07;
            let len = usize::from(header & 0x1F);
            let payload_start = cursor + 1;
            let payload_end = payload_start + len;
            if payload_end > dtd_start {
                break;
            }
            // CTA-861 Extended Tag (7), subtag 6 = HDR Static Metadata Data Block.
            if tag == 7 && len >= 2 && block[payload_start] == 0x06 {
                let eotf = block[payload_start + 1];
                // Bit 2 = SMPTE ST 2084 (PQ / HDR10), Bit 3 = Hybrid Log-Gamma (HLG).
                if (eotf & 0x0C) != 0 {
                    return true;
                }
            }
            cursor = payload_end;
        }
    }
    false
}
