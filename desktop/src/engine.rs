//! Safe Rust FFI bridge to the Blood-compiled `libskissa_png.a` compression engine.
//! Supports PNG, 16-bit PNG, APNG, Animated GIF, JPEG, WebP, SVG, and Android Vector Drawables (AVD).
use crate::vector_raster::{
    animated_avd_to_svg, is_animated_avd, is_animated_svg, rasterize_svg,
};
use std::ffi::CStr;
use std::os::raw::c_char;
use std::time::Instant;

unsafe extern "C" {
    fn skissa_optimize(
        input_ptr: *const u8,
        input_len: usize,
        out_fmt: u8,
        auto_index: u8,
        effort: u8,
        keep_color: u8,
        out_ptr: *mut u8,
        out_len: usize,
    ) -> i64;
    fn blood_thread_enter() -> i32;
    fn blood_thread_leave();
    fn blood_last_trap_code() -> i32;
    fn blood_last_trap_msg() -> *const c_char;
}

struct BloodThreadGuard;

impl BloodThreadGuard {
    fn enter() -> Self {
        unsafe {
            let _ = blood_thread_enter();
        }
        Self
    }
}

impl Drop for BloodThreadGuard {
    fn drop(&mut self) {
        unsafe {
            blood_thread_leave();
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptimizeMode {
    Lossless = 0,
    UiSmart = 1,
    Lossy = 2,
}

impl OptimizeMode {
    pub const ALL: [Self; 3] = [Self::Lossless, Self::UiSmart, Self::Lossy];

    pub fn from_index(i: usize) -> Self {
        Self::ALL.get(i).copied().unwrap_or(Self::UiSmart)
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Lossless => "Lossless",
            Self::UiSmart => "UI Smart",
            Self::Lossy => "Lossy",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effort {
    Fast = 0,
    Balanced = 1,
    Max = 2,
}

impl Effort {
    pub const ALL: [Self; 3] = [Self::Fast, Self::Balanced, Self::Max];

    pub fn from_index(i: usize) -> Self {
        Self::ALL.get(i).copied().unwrap_or(Self::Balanced)
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Fast => "Fast",
            Self::Balanced => "Balanced",
            Self::Max => "Max",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputFormat {
    Same = 0,
    PngApng = 1,
    Gif = 2,
    Webp = 3,
    Jpeg = 4,
    Svg = 5,
    Avd = 6,
}

#[allow(dead_code)]
impl OutputFormat {
    pub const ALL: [Self; 7] = [
        Self::Same,
        Self::PngApng,
        Self::Gif,
        Self::Webp,
        Self::Jpeg,
        Self::Svg,
        Self::Avd,
    ];

    pub fn from_index(i: usize) -> Self {
        Self::ALL.get(i).copied().unwrap_or(Self::Same)
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Same => "Same",
            Self::PngApng => "PNG",
            Self::Gif => "GIF",
            Self::Webp => "WebP",
            Self::Jpeg => "JPEG",
            Self::Svg => "SVG",
            Self::Avd => "AVD",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MetadataFlags {
    pub color: bool,
    pub camera: bool,
    pub gps: bool,
    pub other: bool,
}

impl MetadataFlags {
    pub const STRIP_ALL: Self = Self {
        color: false,
        camera: false,
        gps: false,
        other: false,
    };

    pub const COLOR_ONLY: Self = Self {
        color: true,
        camera: false,
        gps: false,
        other: false,
    };

    pub const KEEP_ALL: Self = Self {
        color: true,
        camera: true,
        gps: true,
        other: true,
    };

    pub fn to_bitmask(self) -> u8 {
        u8::from(self.color)
            | (u8::from(self.camera) << 1)
            | (u8::from(self.gps) << 2)
            | (u8::from(self.other) << 3)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OptimizeConfig {
    pub mode: OptimizeMode,
    pub effort: Effort,
    pub out_fmt: OutputFormat,
    pub meta: MetadataFlags,
}

impl Default for OptimizeConfig {
    fn default() -> Self {
        Self {
            // M11: UI Smart quantizes ui-menus-dark.png to 16 colors (header gradient 95 -> 4
            // unique colors) identically at Fast and Balanced; default to pixel-identical Lossless.
            mode: OptimizeMode::Lossless,
            effort: Effort::Balanced,
            out_fmt: OutputFormat::Same,
            meta: MetadataFlags::COLOR_ONLY,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Apng,
    Gif,
    Jpeg,
    Webp,
    AnimatedWebp,
    Svg,
    AnimatedSvg,
    Avd,
    AnimatedAvd,
    Unknown,
}

impl ImageFormat {
    pub fn label(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Apng => "APNG",
            Self::Gif => "GIF",
            Self::Jpeg => "JPEG",
            Self::Webp => "WebP",
            Self::AnimatedWebp => "WebP (anim)",
            Self::Svg => "SVG",
            Self::AnimatedSvg => "SVG (anim)",
            Self::Avd => "AVD",
            Self::AnimatedAvd => "AVD (anim)",
            Self::Unknown => "Unknown",
        }
    }

    pub fn is_animated(self) -> bool {
        matches!(
            self,
            Self::Apng | Self::Gif | Self::AnimatedWebp | Self::AnimatedSvg | Self::AnimatedAvd
        )
    }

    pub fn is_vector(self) -> bool {
        matches!(
            self,
            Self::Svg | Self::AnimatedSvg | Self::Avd | Self::AnimatedAvd
        )
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Gif => "gif",
            Self::Jpeg => "jpg",
            Self::Webp | Self::AnimatedWebp => "webp",
            Self::Svg | Self::AnimatedSvg => "svg",
            Self::Avd | Self::AnimatedAvd => "xml",
            _ => "png",
        }
    }
}

/// Fast header inspection (format + width x height) for PNG, APNG, GIF, JPEG, WebP, SVG, and AVD.
pub fn inspect_header(bytes: &[u8]) -> (ImageFormat, u32, u32) {
    if bytes.len() >= 10 && (&bytes[0..6] == b"GIF87a" || &bytes[0..6] == b"GIF89a") {
        let w = u16::from_le_bytes([bytes[6], bytes[7]]) as u32;
        let h = u16::from_le_bytes([bytes[8], bytes[9]]) as u32;
        return (ImageFormat::Gif, w, h);
    }
    if bytes.len() >= 24 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
        let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        let mut is_apng = false;
        let mut pos = 8usize;
        while pos + 12 <= bytes.len() {
            let len = u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]]) as usize;
            let tag = &bytes[pos + 4..pos + 8];
            if tag == b"acTL" {
                is_apng = true;
                break;
            }
            if tag == b"IDAT" || tag == b"IEND" {
                break;
            }
            let Some(next) = pos.checked_add(12).and_then(|n| n.checked_add(len)) else {
                break;
            };
            pos = next;
        }
        return (if is_apng { ImageFormat::Apng } else { ImageFormat::Png }, w, h);
    }
    if bytes.len() >= 3 && bytes[0] == 0xff && bytes[1] == 0xd8 && bytes[2] == 0xff {
        let (w, h) = parse_jpeg_dims(bytes);
        return (ImageFormat::Jpeg, w, h);
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return parse_webp_header(bytes);
    }
    if let Some(head) = utf8_prefix(bytes, 4096) {
        let trimmed = head.trim_start_matches('\u{feff}').trim_start();
        let lower = trimmed.to_ascii_lowercase();
        if lower.contains("<svg") {
            let fmt = if is_animated_svg(bytes) {
                ImageFormat::AnimatedSvg
            } else {
                ImageFormat::Svg
            };
            let (w, h) = parse_svg_dims(bytes);
            return (fmt, w, h);
        }
        if is_animated_avd(bytes) {
            let (w, h) = parse_avd_dims(bytes);
            return (ImageFormat::AnimatedAvd, w, h);
        }
        if lower.contains("<vector") && lower.contains("android") {
            let (w, h) = parse_avd_dims(bytes);
            return (ImageFormat::Avd, w, h);
        }
    }
    (ImageFormat::Unknown, 0, 0)
}

fn utf8_prefix(bytes: &[u8], max_len: usize) -> Option<&str> {
    let slice = &bytes[..bytes.len().min(max_len)];
    match std::str::from_utf8(slice) {
        Ok(s) => Some(s),
        Err(e) if e.valid_up_to() > 0 => std::str::from_utf8(&slice[..e.valid_up_to()]).ok(),
        Err(_) => None,
    }
}

fn parse_webp_header(data: &[u8]) -> (ImageFormat, u32, u32) {
    let mut pos = 12usize;
    let mut found_dims = false;
    let mut width = 0u32;
    let mut height = 0u32;
    let mut animated = false;

    while pos + 8 <= data.len() {
        let tag = &data[pos..pos + 4];
        let chunk_size = u32::from_le_bytes([
            data[pos + 4],
            data[pos + 5],
            data[pos + 6],
            data[pos + 7],
        ]) as usize;
        let payload_start = pos + 8;
        let payload_end = data.len().min(payload_start.saturating_add(chunk_size));
        let payload = &data[payload_start..payload_end];

        match tag {
            b"VP8X" if payload.len() >= 10 => {
                if payload[0] & 0x02 != 0 {
                    animated = true;
                }
                if !found_dims {
                    width = u32::from_le_bytes([payload[4], payload[5], payload[6], 0]) + 1;
                    height = u32::from_le_bytes([payload[7], payload[8], payload[9], 0]) + 1;
                    found_dims = true;
                }
            }
            b"VP8L" if !found_dims && payload.len() >= 5 && payload[0] == 0x2F => {
                let bits = u32::from_le_bytes([payload[1], payload[2], payload[3], payload[4]]);
                width = (bits & 0x3FFF) + 1;
                height = ((bits >> 14) & 0x3FFF) + 1;
                found_dims = true;
            }
            b"VP8 " if !found_dims && payload.len() >= 10 && payload[3..6] == [0x9D, 0x01, 0x2A] => {
                width = (u16::from_le_bytes([payload[6], payload[7]]) & 0x3FFF) as u32;
                height = (u16::from_le_bytes([payload[8], payload[9]]) & 0x3FFF) as u32;
                found_dims = true;
            }
            b"ANIM" => {
                animated = true;
            }
            _ => {}
        }

        if animated && found_dims {
            break;
        }

        let padded = chunk_size.saturating_add(chunk_size & 1);
        let Some(next) = payload_start.checked_add(padded) else {
            break;
        };
        if next <= pos {
            break;
        }
        pos = next;
    }

    let fmt = if animated {
        ImageFormat::AnimatedWebp
    } else {
        ImageFormat::Webp
    };
    (fmt, width, height)
}

fn find_opening_tag<'a>(xml: &'a str, tag_name: &str) -> Option<&'a str> {
    let lower = xml.to_ascii_lowercase();
    let needle = format!("<{}", tag_name.to_ascii_lowercase());
    let mut search_from = 0usize;
    while let Some(rel) = lower[search_from..].find(&needle) {
        let start = search_from + rel;
        let after = start + needle.len();
        let valid_boundary = lower
            .as_bytes()
            .get(after)
            .is_some_and(|b| b.is_ascii_whitespace() || *b == b'>' || *b == b'/');
        if valid_boundary {
            let mut quote: Option<u8> = None;
            for (offset, &b) in xml.as_bytes()[after..].iter().enumerate() {
                match quote {
                    Some(q) if b == q => quote = None,
                    Some(_) => {}
                    None if b == b'"' || b == b'\'' => quote = Some(b),
                    None if b == b'>' => return Some(&xml[start..=after + offset]),
                    None => {}
                }
            }
            return None;
        }
        search_from = after;
    }
    None
}

fn find_xml_attr<'a>(tag: &'a str, attr_name: &str) -> Option<&'a str> {
    let lower_tag = tag.to_ascii_lowercase();
    let lower_attr = attr_name.to_ascii_lowercase();
    let mut search_from = 0usize;
    while let Some(rel) = lower_tag[search_from..].find(&lower_attr) {
        let start = search_from + rel;
        let preceded_by_ws = start > 0 && tag.as_bytes()[start - 1].is_ascii_whitespace();
        let mut cursor = start + lower_attr.len();
        if preceded_by_ws {
            while cursor < tag.len() && tag.as_bytes()[cursor].is_ascii_whitespace() {
                cursor += 1;
            }
            if tag.as_bytes().get(cursor) == Some(&b'=') {
                cursor += 1;
                while cursor < tag.len() && tag.as_bytes()[cursor].is_ascii_whitespace() {
                    cursor += 1;
                }
                if let Some(&q @ (b'"' | b'\'')) = tag.as_bytes().get(cursor) {
                    let val_start = cursor + 1;
                    if let Some(end_rel) = tag[val_start..].find(q as char) {
                        return Some(&tag[val_start..val_start + end_rel]);
                    }
                    return None;
                }
            }
        }
        search_from = start + lower_attr.len();
    }
    None
}

fn parse_dim_number(raw: &str, suffixes: &[&str]) -> Option<u32> {
    let mut s = raw.trim();
    let lower = s.to_ascii_lowercase();
    for suffix in suffixes {
        if lower.ends_with(suffix) {
            s = s[..s.len() - suffix.len()].trim_end();
            break;
        }
    }
    let val = s.parse::<f64>().ok()?;
    if val.is_finite() && val > 0.0 && val <= u32::MAX as f64 {
        Some(val.round() as u32)
    } else {
        None
    }
}

fn parse_svg_dims(bytes: &[u8]) -> (u32, u32) {
    let Some(xml) = utf8_prefix(bytes, 16_384) else {
        return (0, 0);
    };
    let Some(tag) = find_opening_tag(xml, "svg") else {
        return (0, 0);
    };
    if let Some(vb) = find_xml_attr(tag, "viewBox") {
        let mut parts = vb
            .split(|c: char| c.is_ascii_whitespace() || c == ',')
            .filter(|s| !s.is_empty());
        if let (Some(_), Some(_), Some(w_str), Some(h_str)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
            && let (Some(w), Some(h)) = (parse_dim_number(w_str, &[]), parse_dim_number(h_str, &[]))
        {
            return (w, h);
        }
    }
    let w = find_xml_attr(tag, "width")
        .and_then(|v| parse_dim_number(v, &["px", "pt"]))
        .unwrap_or(0);
    let h = find_xml_attr(tag, "height")
        .and_then(|v| parse_dim_number(v, &["px", "pt"]))
        .unwrap_or(0);
    (w, h)
}

fn parse_avd_dims(bytes: &[u8]) -> (u32, u32) {
    let Some(xml) = utf8_prefix(bytes, 16_384) else {
        return (0, 0);
    };
    let Some(tag) = find_opening_tag(xml, "vector") else {
        return (0, 0);
    };
    let vw = find_xml_attr(tag, "android:viewportWidth").and_then(|v| parse_dim_number(v, &[]));
    let vh = find_xml_attr(tag, "android:viewportHeight").and_then(|v| parse_dim_number(v, &[]));
    if let (Some(w), Some(h)) = (vw, vh) {
        return (w, h);
    }
    let w = find_xml_attr(tag, "android:width")
        .and_then(|v| parse_dim_number(v, &["dip", "dp", "px"]))
        .unwrap_or(0);
    let h = find_xml_attr(tag, "android:height")
        .and_then(|v| parse_dim_number(v, &["dip", "dp", "px"]))
        .unwrap_or(0);
    (w, h)
}

fn parse_jpeg_dims(data: &[u8]) -> (u32, u32) {
    let mut i = 2usize;
    while i + 4 < data.len() {
        if data[i] != 0xff {
            break;
        }
        while i < data.len() && data[i] == 0xff {
            i += 1;
        }
        if i >= data.len() {
            break;
        }
        let m = data[i];
        i += 1;
        if m == 0xd9 || m == 0xda {
            break;
        }
        if i + 2 > data.len() {
            break;
        }
        let len = u16::from_be_bytes([data[i], data[i + 1]]) as usize;
        if matches!(m, 0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf) && i + 7 <= data.len()
        {
            let h = u16::from_be_bytes([data[i + 3], data[i + 4]]) as u32;
            let w = u16::from_be_bytes([data[i + 5], data[i + 6]]) as u32;
            return (w, h);
        }
        if len < 2 {
            break;
        }
        i = i.saturating_add(len);
    }
    (0, 0)
}

pub struct OptimizeOutput {
    pub bytes: Vec<u8>,
    pub out_format: ImageFormat,
    pub elapsed_ms: u64,
}

/// Optimize or cross-convert any supported format in-process using Blood (`libskissa_png.a`)
/// plus `rune-svg` (`animated`) for static & declarative animated vector rasterization!
pub fn optimize_bytes(input: &[u8], cfg: OptimizeConfig) -> Result<OptimizeOutput, String> {
    if input.is_empty() {
        return Err("Empty input file".to_owned());
    }
    let started = Instant::now();
    let (in_fmt, _, _) = inspect_header(input);

    // Handle Android `<animated-vector>` -> SMIL SVG conversion
    if in_fmt == ImageFormat::AnimatedAvd && cfg.out_fmt == OutputFormat::Svg {
        let svg_bytes = animated_avd_to_svg(input)?;
        let mut out = run_blood_optimize(
            &svg_bytes,
            OptimizeConfig {
                out_fmt: OutputFormat::Same,
                ..cfg
            },
        )?;
        out.elapsed_ms = started.elapsed().as_millis() as u64;
        return Ok(out);
    }

    // Handle Vector (SVG / Animated SVG / AVD / Animated AVD) -> Raster (PNG/APNG, GIF, WebP, JPEG)!
    let wants_raster = matches!(
        cfg.out_fmt,
        OutputFormat::PngApng | OutputFormat::Gif | OutputFormat::Webp | OutputFormat::Jpeg
    );
    if in_fmt.is_vector() && wants_raster {
        let svg_bytes: Vec<u8> = match in_fmt {
            ImageFormat::Svg | ImageFormat::AnimatedSvg => input.to_vec(),
            ImageFormat::AnimatedAvd => animated_avd_to_svg(input)?,
            ImageFormat::Avd => {
                let res = run_blood_optimize(
                    input,
                    OptimizeConfig {
                        mode: OptimizeMode::Lossless,
                        effort: Effort::Fast,
                        out_fmt: OutputFormat::Svg,
                        meta: MetadataFlags::STRIP_ALL,
                    },
                )?;
                res.bytes
            }
            _ => unreachable!(),
        };
        let is_anim = in_fmt.is_animated();
        let max_side = if is_anim { 256 } else { 512 };
        let fps = if cfg.out_fmt == OutputFormat::Gif { 18 } else { 24 };
        let raster = rasterize_svg(&svg_bytes, max_side, fps)?;
        let mut out = run_blood_optimize(&raster.png_or_apng, cfg)?;
        out.elapsed_ms = started.elapsed().as_millis() as u64;
        return Ok(out);
    }

    let mut out = run_blood_optimize(input, cfg)?;
    out.elapsed_ms = started.elapsed().as_millis() as u64;
    Ok(out)
}

fn run_blood_optimize(input: &[u8], cfg: OptimizeConfig) -> Result<OptimizeOutput, String> {
    let _guard = BloodThreadGuard::enter();
    let started = Instant::now();

    let mut out_cap = (input.len().saturating_mul(2)).saturating_add(65_536).max(262_144);
    for _ in 0..4 {
        let mut out = vec![0u8; out_cap];
        let written = unsafe {
            skissa_optimize(
                input.as_ptr(),
                input.len(),
                cfg.out_fmt as u8,
                cfg.mode as u8,
                cfg.effort as u8,
                cfg.meta.to_bitmask(),
                out.as_mut_ptr(),
                out.len(),
            )
        };
        let trap = unsafe { blood_last_trap_code() };
        if trap != 0 {
            let msg_ptr = unsafe { blood_last_trap_msg() };
            let msg = if msg_ptr.is_null() {
                format!("Blood runtime trap {trap}")
            } else {
                unsafe { CStr::from_ptr(msg_ptr) }.to_string_lossy().into_owned()
            };
            return Err(msg);
        }
        if written == -2 {
            out_cap = out_cap.saturating_mul(3);
            continue;
        }
        if written < 0 {
            return Err("Could not decode file (PNG, APNG, GIF, JPEG, WebP, SVG, or AVD XML required)".to_owned());
        }
        let len = usize::try_from(written).map_err(|_| "Invalid output length".to_owned())?;
        out.truncate(len);
        let (out_format, _, _) = inspect_header(&out);
        return Ok(OptimizeOutput {
            bytes: out,
            out_format,
            elapsed_ms: started.elapsed().as_millis() as u64,
        });
    }
    Err("Output exceeded buffer retry limit".to_owned())
}

pub fn format_bytes(n: usize) -> String {
    if n < 1024 {
        format!("{n} B")
    } else if n < 1024 * 1024 {
        format!("{:.1} KB", n as f64 / 1024.0)
    } else {
        format!("{:.2} MB", n as f64 / (1024.0 * 1024.0))
    }
}

pub fn output_filename(orig_name: &str, out_fmt: ImageFormat) -> String {
    let stem = orig_name
        .rsplit_once('.')
        .map(|(s, _)| s)
        .unwrap_or(orig_name);
    format!("{stem}.{}", out_fmt.extension())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_uses_lossless_mode() {
        let cfg = OptimizeConfig::default();
        assert_eq!(cfg.mode, OptimizeMode::Lossless);
        assert_eq!(cfg.effort, Effort::Balanced);
    }

    #[test]
    fn image_format_flags_and_extensions() {
        assert_eq!(ImageFormat::AnimatedWebp.label(), "WebP (anim)");
        assert!(ImageFormat::AnimatedWebp.is_animated());
        assert!(!ImageFormat::AnimatedWebp.is_vector());
        assert_eq!(ImageFormat::AnimatedWebp.extension(), "webp");

        assert!(!ImageFormat::Webp.is_animated());
        assert!(!ImageFormat::Webp.is_vector());
        assert_eq!(ImageFormat::Webp.extension(), "webp");

        assert!(ImageFormat::AnimatedSvg.is_animated());
        assert!(ImageFormat::AnimatedSvg.is_vector());
        assert!(ImageFormat::AnimatedAvd.is_animated());
        assert!(ImageFormat::AnimatedAvd.is_vector());
        assert!(!ImageFormat::Svg.is_animated());
        assert!(ImageFormat::Svg.is_vector());
        assert!(!ImageFormat::Avd.is_animated());
        assert!(ImageFormat::Avd.is_vector());
    }

    #[test]
    fn inspect_webp_vp8x_animated_dims() {
        let w_m1: u32 = 320 - 1;
        let h_m1: u32 = 240 - 1;
        let mut bytes = vec![0u8; 30];
        bytes[0..4].copy_from_slice(b"RIFF");
        bytes[4..8].copy_from_slice(&22u32.to_le_bytes());
        bytes[8..12].copy_from_slice(b"WEBP");
        bytes[12..16].copy_from_slice(b"VP8X");
        bytes[16..20].copy_from_slice(&10u32.to_le_bytes());
        bytes[20] = 0x02; // animation flag
        bytes[24..27].copy_from_slice(&w_m1.to_le_bytes()[0..3]);
        bytes[27..30].copy_from_slice(&h_m1.to_le_bytes()[0..3]);

        let (fmt, w, h) = inspect_header(&bytes);
        assert_eq!(fmt, ImageFormat::AnimatedWebp);
        assert!(fmt.is_animated());
        assert_eq!((w, h), (320, 240));
    }

    #[test]
    fn inspect_webp_vp8x_anim_chunk_fallback() {
        let w_m1: u32 = 100 - 1;
        let h_m1: u32 = 50 - 1;
        let mut bytes = vec![0u8; 30];
        bytes[0..4].copy_from_slice(b"RIFF");
        bytes[4..8].copy_from_slice(&36u32.to_le_bytes());
        bytes[8..12].copy_from_slice(b"WEBP");
        bytes[12..16].copy_from_slice(b"VP8X");
        bytes[16..20].copy_from_slice(&10u32.to_le_bytes());
        bytes[20] = 0x00; // flag omitted
        bytes[24..27].copy_from_slice(&w_m1.to_le_bytes()[0..3]);
        bytes[27..30].copy_from_slice(&h_m1.to_le_bytes()[0..3]);
        // Append ANIM chunk (6-byte payload)
        bytes.extend_from_slice(b"ANIM");
        bytes.extend_from_slice(&6u32.to_le_bytes());
        bytes.extend_from_slice(&[0u8; 6]);

        let (fmt, w, h) = inspect_header(&bytes);
        assert_eq!(fmt, ImageFormat::AnimatedWebp);
        assert!(fmt.is_animated());
        assert_eq!((w, h), (100, 50));
    }

    #[test]
    fn inspect_webp_vp8l_dims() {
        let w_m1: u32 = 640 - 1;
        let h_m1: u32 = 480 - 1;
        let packed = (w_m1 & 0x3FFF) | ((h_m1 & 0x3FFF) << 14);
        let mut bytes = vec![0u8; 25];
        bytes[0..4].copy_from_slice(b"RIFF");
        bytes[4..8].copy_from_slice(&17u32.to_le_bytes());
        bytes[8..12].copy_from_slice(b"WEBP");
        bytes[12..16].copy_from_slice(b"VP8L");
        bytes[16..20].copy_from_slice(&5u32.to_le_bytes());
        bytes[20] = 0x2F;
        bytes[21..25].copy_from_slice(&packed.to_le_bytes());

        let (fmt, w, h) = inspect_header(&bytes);
        assert_eq!(fmt, ImageFormat::Webp);
        assert!(!fmt.is_animated());
        assert_eq!((w, h), (640, 480));
    }

    #[test]
    fn inspect_webp_vp8_lossy_dims() {
        let mut bytes = vec![0u8; 30];
        bytes[0..4].copy_from_slice(b"RIFF");
        bytes[4..8].copy_from_slice(&22u32.to_le_bytes());
        bytes[8..12].copy_from_slice(b"WEBP");
        bytes[12..16].copy_from_slice(b"VP8 ");
        bytes[16..20].copy_from_slice(&10u32.to_le_bytes());
        bytes[23..26].copy_from_slice(&[0x9D, 0x01, 0x2A]);
        bytes[26..28].copy_from_slice(&(512u16 | 0x8000).to_le_bytes());
        bytes[28..30].copy_from_slice(&(256u16 | 0x4000).to_le_bytes());

        let (fmt, w, h) = inspect_header(&bytes);
        assert_eq!(fmt, ImageFormat::Webp);
        assert!(!fmt.is_animated());
        assert_eq!((w, h), (512, 256));
    }

    #[test]
    fn inspect_svg_viewbox_and_units() {
        let svg_vb = br#"<?xml version="1.0"?>
<svg xmlns="http://www.w3.org/2000/svg" width="999" height="999" viewBox="0, 0, 128.4, 64.6">
  <rect width="10" height="20"/>
</svg>"#;
        let (fmt, w, h) = inspect_header(svg_vb);
        assert_eq!(fmt, ImageFormat::Svg);
        assert!(!fmt.is_animated());
        assert!(fmt.is_vector());
        assert_eq!((w, h), (128, 65));

        let svg_units = br#"<svg xmlns="http://www.w3.org/2000/svg" width="200px" height="150.5pt">
  <rect width="10" height="20"/>
</svg>"#;
        let (fmt, w, h) = inspect_header(svg_units);
        assert_eq!(fmt, ImageFormat::Svg);
        assert_eq!((w, h), (200, 151));

        let badge = include_bytes!("../../web/public/samples/skissa-badge.svg");
        assert_eq!(inspect_header(badge), (ImageFormat::Svg, 128, 128));

        let anim = include_bytes!("../../web/public/samples/anim-press.svg");
        assert_eq!(inspect_header(anim), (ImageFormat::AnimatedSvg, 128, 128));
    }

    #[test]
    fn inspect_avd_and_animated_avd_dims() {
        let avd_vp = br#"<vector xmlns:android="http://schemas.android.com/apk/res/android"
    android:width="24dp"
    android:height="24dp"
    android:viewportWidth="48.2"
    android:viewportHeight="96.7">
    <path android:pathData="M0,0L1,1"/>
</vector>"#;
        let (fmt, w, h) = inspect_header(avd_vp);
        assert_eq!(fmt, ImageFormat::Avd);
        assert!(!fmt.is_animated());
        assert!(fmt.is_vector());
        assert_eq!((w, h), (48, 97));

        let avd_dp = br#"<vector xmlns:android="http://schemas.android.com/apk/res/android"
    android:width="32dip"
    android:height="16px">
</vector>"#;
        let (fmt, w, h) = inspect_header(avd_dp);
        assert_eq!(fmt, ImageFormat::Avd);
        assert_eq!((w, h), (32, 16));

        let anim_avd = br#"<animated-vector xmlns:android="http://schemas.android.com/apk/res/android"
    xmlns:aapt="http://schemas.android.com/aapt">
    <aapt:attr name="android:drawable">
        <vector android:width="24dp" android:height="24dp"
            android:viewportWidth="64" android:viewportHeight="32">
            <group android:name="g"/>
        </vector>
    </aapt:attr>
</animated-vector>"#;
        let (fmt, w, h) = inspect_header(anim_avd);
        assert_eq!(fmt, ImageFormat::AnimatedAvd);
        assert!(fmt.is_animated());
        assert!(fmt.is_vector());
        assert_eq!((w, h), (64, 32));
    }
}
