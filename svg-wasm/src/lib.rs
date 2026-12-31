//! Zero-import WebAssembly companion for Skissa Web:
//! Compiles upstream `rune-svg` (`animated`, anomalyco/rune#13832) + Android `<animated-vector>`
//! translation to `wasm32-unknown-unknown` so browsers can deterministically rasterize static
//! and declarative animated SVGs (SMIL + CSS `@keyframes`) and Android `<animated-vector>` XMLs
//! into PNG / APNG streams for Skissa's Blood WASM compressor (`skissa_png.wasm`).

use rune_svg::{SvgOptions, compile_svg, render_compiled_svg_pixmap, render_compiled_svg_pixmap_at};
use std::alloc::{Layout, alloc, dealloc};
use std::slice;
use std::time::Duration;

#[unsafe(no_mangle)]
pub extern "C" fn svg_alloc(size: usize) -> *mut u8 {
    let sz = size.max(1);
    let Ok(layout) = Layout::from_size_align(sz, 8) else {
        return std::ptr::null_mut();
    };
    unsafe { alloc(layout) }
}

#[unsafe(no_mangle)]
pub extern "C" fn svg_free(ptr: *mut u8, size: usize) {
    if ptr.is_null() {
        return;
    }
    let sz = size.max(1);
    if let Ok(layout) = Layout::from_size_align(sz, 8) {
        unsafe { dealloc(ptr, layout) };
    }
}

const MAX_VECTOR_BYTES: usize = 16 * 1024 * 1024;
const MAX_TARGETS: usize = 256;

fn xml_escape_attr(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

fn sanitize_num_attr(raw: &str, fallback: &str) -> String {
    let s = raw.trim();
    if s.parse::<f64>().is_ok_and(|v| v.is_finite()) {
        s.to_owned()
    } else {
        fallback.to_owned()
    }
}

/// Returns 1 if input SVG or Android `<animated-vector>` is animated, 0 if static, -1 on error.
#[unsafe(no_mangle)]
pub extern "C" fn svg_is_animated(in_ptr: *const u8, in_len: usize) -> i32 {
    if in_ptr.is_null() || in_len == 0 || in_len > MAX_VECTOR_BYTES {
        return -1;
    }
    let input = unsafe { slice::from_raw_parts(in_ptr, in_len) };
    if is_animated_avd(input) {
        return 1;
    }
    match compile_svg(input, &SvgOptions::default()) {
        Ok(c) => i32::from(c.is_animated()),
        Err(_) => -1,
    }
}

/// Translate Android `<animated-vector>` XML into SMIL-animated `<svg>`.
/// Returns bytes written (>= 0), -1 on error, -2 if output buffer is too small.
#[unsafe(no_mangle)]
pub extern "C" fn avd_anim_to_svg(
    in_ptr: *const u8,
    in_len: usize,
    out_ptr: *mut u8,
    out_cap: usize,
) -> i32 {
    if in_ptr.is_null() || out_ptr.is_null() || in_len == 0 || in_len > MAX_VECTOR_BYTES {
        return -1;
    }
    let input = unsafe { slice::from_raw_parts(in_ptr, in_len) };
    let Ok(svg) = animated_avd_to_svg_inner(input) else {
        return -1;
    };
    if svg.len() > out_cap {
        return -2;
    }
    let Ok(len_i32) = i32::try_from(svg.len()) else {
        return -1;
    };
    unsafe {
        std::ptr::copy_nonoverlapping(svg.as_ptr(), out_ptr, svg.len());
    }
    len_i32
}

/// Deterministically rasterize static/animated SVG (or Android `<animated-vector>`) into a raw
/// PNG (static) or APNG (animated) byte stream ready for `skissa_png.wasm` compression.
/// Returns bytes written (>= 0), -1 on error, -2 if `out_cap` is too small.
#[unsafe(no_mangle)]
pub extern "C" fn svg_rasterize_to_apng(
    in_ptr: *const u8,
    in_len: usize,
    max_side: u32,
    fps: u32,
    out_ptr: *mut u8,
    out_cap: usize,
) -> i32 {
    if in_ptr.is_null() || out_ptr.is_null() || in_len == 0 || in_len > MAX_VECTOR_BYTES {
        return -1;
    }
    let input = unsafe { slice::from_raw_parts(in_ptr, in_len) };
    let owned_svg;
    let svg_bytes = if is_animated_avd(input) {
        let Ok(s) = animated_avd_to_svg_inner(input) else {
            return -1;
        };
        owned_svg = s;
        owned_svg.as_slice()
    } else {
        input
    };

    let Ok(png_or_apng) = rasterize_svg_inner(svg_bytes, max_side.clamp(32, 1024), fps.clamp(8, 30) as u16) else {
        return -1;
    };
    if png_or_apng.len() > out_cap {
        return -2;
    }
    let Ok(len_i32) = i32::try_from(png_or_apng.len()) else {
        return -1;
    };
    unsafe {
        std::ptr::copy_nonoverlapping(png_or_apng.as_ptr(), out_ptr, png_or_apng.len());
    }
    len_i32
}

fn is_animated_avd(bytes: &[u8]) -> bool {
    let Ok(head) = std::str::from_utf8(&bytes[..bytes.len().min(2048)]) else {
        return false;
    };
    let lo = head.to_ascii_lowercase();
    lo.contains("<animated-vector") && lo.contains("android")
}

fn animated_avd_to_svg_inner(xml: &[u8]) -> Result<Vec<u8>, ()> {
    let text = std::str::from_utf8(xml).map_err(|_| ())?;
    let vec_start = text.find("<vector").ok_or(())?;
    let vec_end = text[vec_start..]
        .find("</vector>")
        .map(|i| vec_start + i + "</vector>".len())
        .ok_or(())?;
    let vector_xml = &text[vec_start..vec_end];

    let vw = sanitize_num_attr(extract_attr(vector_xml, "android:viewportWidth").unwrap_or("24"), "24");
    let vh = sanitize_num_attr(extract_attr(vector_xml, "android:viewportHeight").unwrap_or("24"), "24");

    let mut anims_by_target: Vec<(String, Vec<String>)> = Vec::new();
    let mut search = &text[vec_end..];
    while let Some(t_start) = search.find("<target") {
        if anims_by_target.len() >= MAX_TARGETS { break; }
        let rest = &search[t_start..];
        let Some(t_end_rel) = rest.find("</target>") else { break };
        let target_block = &rest[..t_end_rel];
        if let Some(target_name) = extract_attr(target_block, "android:name") {
            let mut smil_nodes = Vec::new();
            let mut oa_scan = target_block;
            while let Some(oa_pos) = oa_scan.find("<objectAnimator") {
                if smil_nodes.len() >= 32 { break; }
                let oa_rest = &oa_scan[oa_pos..];
                let Some(oa_end) = oa_rest.find('>') else { break };
                if let Some(smil) = object_animator_to_smil(&oa_rest[..=oa_end]) {
                    smil_nodes.push(smil);
                }
                oa_scan = &oa_rest[oa_end + 1..];
            }
            if !smil_nodes.is_empty() {
                anims_by_target.push((target_name.to_owned(), smil_nodes));
            }
        }
        search = &rest[t_end_rel + "</target>".len()..];
    }

    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{vw}" height="{vh}" viewBox="0 0 {vw} {vh}">"#
    );
    let mut cursor = vector_xml;
    while let Some(lt) = cursor.find('<') {
        let rest = &cursor[lt..];
        let Some(gt) = rest.find('>') else { break };
        let tag = &rest[..=gt];
        if tag.starts_with("<group") {
            let name = extract_attr(tag, "android:name");
            let px = sanitize_num_attr(extract_attr(tag, "android:pivotX").unwrap_or("0"), "0");
            let py = sanitize_num_attr(extract_attr(tag, "android:pivotY").unwrap_or("0"), "0");
            let rot = extract_attr(tag, "android:rotation").map(|r| sanitize_num_attr(r, "0"));
            let tx = extract_attr(tag, "android:translateX").map(|v| sanitize_num_attr(v, "0"));
            let ty = extract_attr(tag, "android:translateY").map(|v| sanitize_num_attr(v, "0"));
            svg.push_str("<g");
            if let Some(n) = name {
                svg.push_str(&format!(r#" id="{}""#, xml_escape_attr(n)));
            }
            let mut tf = String::new();
            if tx.is_some() || ty.is_some() {
                tf.push_str(&format!("translate({} {}) ", tx.as_deref().unwrap_or("0"), ty.as_deref().unwrap_or("0")));
            }
            if let Some(ref r) = rot {
                tf.push_str(&format!("rotate({r} {px} {py})"));
            }
            if !tf.is_empty() {
                svg.push_str(&format!(r#" transform="{}""#, tf.trim()));
            }
            svg.push('>');
            if let Some(n) = name {
                attach_target_smil(&mut svg, n, &px, &py, &anims_by_target);
            }
            if tag.ends_with("/>") {
                svg.push_str("</g>");
            }
        } else if tag.starts_with("</group") {
            svg.push_str("</g>");
        } else if tag.starts_with("<path") {
            let name = extract_attr(tag, "android:name");
            let d = xml_escape_attr(extract_attr(tag, "android:pathData").unwrap_or(""));
            let fill = xml_escape_attr(
                &extract_attr(tag, "android:fillColor")
                    .map(android_color_to_svg)
                    .unwrap_or_else(|| "none".to_owned()),
            );
            let stroke = extract_attr(tag, "android:strokeColor").map(|c| xml_escape_attr(&android_color_to_svg(c)));
            let sw = extract_attr(tag, "android:strokeWidth").map(|w| sanitize_num_attr(w, "1"));
            let fa = extract_attr(tag, "android:fillAlpha").map(|a| sanitize_num_attr(a, "1"));
            svg.push_str(&format!(r#"<path d="{d}" fill="{fill}""#));
            if let Some(n) = name { svg.push_str(&format!(r#" id="{}""#, xml_escape_attr(n))); }
            if let Some(sc) = stroke { svg.push_str(&format!(r#" stroke="{sc}""#)); }
            if let Some(w) = sw { svg.push_str(&format!(r#" stroke-width="{w}""#)); }
            if let Some(a) = fa { svg.push_str(&format!(r#" fill-opacity="{a}""#)); }
            if let Some(n) = name && anims_by_target.iter().any(|(k, _)| k == n) {
                svg.push('>');
                attach_target_smil(&mut svg, n, "0", "0", &anims_by_target);
                svg.push_str("</path>");
            } else {
                svg.push_str("/>");
            }
        }
        cursor = &rest[gt + 1..];
    }
    svg.push_str("</svg>");
    Ok(svg.into_bytes())
}

fn attach_target_smil(svg: &mut String, name: &str, px: &str, py: &str, map: &[(String, Vec<String>)]) {
    for (k, nodes) in map {
        if k == name {
            for node in nodes {
                svg.push_str(&node.replace("__PX__", px).replace("__PY__", py));
            }
        }
    }
}

fn object_animator_to_smil(tag: &str) -> Option<String> {
    let prop = extract_attr(tag, "android:propertyName")?;
    let from_raw = extract_attr(tag, "android:valueFrom")?;
    let to_raw = extract_attr(tag, "android:valueTo")?;
    let dur_ms: u64 = extract_attr(tag, "android:duration").and_then(|s| s.parse().ok()).unwrap_or(1000).clamp(16, 60_000);
    let delay_ms: u64 = extract_attr(tag, "android:startOffset").and_then(|s| s.parse().ok()).unwrap_or(0).min(60_000);
    let repeat = match extract_attr(tag, "android:repeatCount") {
        Some("-1") | Some("infinite") => "indefinite".to_owned(),
        Some(n) if n.parse::<u32>().is_ok() => (n.parse::<u32>().unwrap_or(0).min(100) + 1).to_string(),
        _ => "indefinite".to_owned(),
    };
    let begin = if delay_ms > 0 { format!(r#" begin="{delay_ms}ms""#) } else { String::new() };
    let from = sanitize_num_attr(from_raw, "0");
    let to = sanitize_num_attr(to_raw, "0");
    match prop {
        "rotation" => Some(format!(r#"<animateTransform attributeName="transform" type="rotate" from="{from} __PX__ __PY__" to="{to} __PX__ __PY__" dur="{dur_ms}ms"{begin} repeatCount="{repeat}"/>"#)),
        "scaleX" | "scaleY" => Some(format!(r#"<animateTransform attributeName="transform" type="scale" from="{from}" to="{to}" dur="{dur_ms}ms"{begin} repeatCount="{repeat}" additive="sum"/>"#)),
        "translateX" => Some(format!(r#"<animateTransform attributeName="transform" type="translate" from="{from} 0" to="{to} 0" dur="{dur_ms}ms"{begin} repeatCount="{repeat}" additive="sum"/>"#)),
        "translateY" => Some(format!(r#"<animateTransform attributeName="transform" type="translate" from="0 {from}" to="0 {to}" dur="{dur_ms}ms"{begin} repeatCount="{repeat}" additive="sum"/>"#)),
        "alpha" => Some(format!(r#"<animate attributeName="opacity" from="{from}" to="{to}" dur="{dur_ms}ms"{begin} repeatCount="{repeat}"/>"#)),
        "fillAlpha" => Some(format!(r#"<animate attributeName="fill-opacity" from="{from}" to="{to}" dur="{dur_ms}ms"{begin} repeatCount="{repeat}"/>"#)),
        "strokeAlpha" => Some(format!(r#"<animate attributeName="stroke-opacity" from="{from}" to="{to}" dur="{dur_ms}ms"{begin} repeatCount="{repeat}"/>"#)),
        "fillColor" => Some(format!(r#"<animate attributeName="fill" from="{}" to="{}" dur="{dur_ms}ms"{begin} repeatCount="{repeat}"/>"#, xml_escape_attr(&android_color_to_svg(from_raw)), xml_escape_attr(&android_color_to_svg(to_raw)))),
        "strokeColor" => Some(format!(r#"<animate attributeName="stroke" from="{}" to="{}" dur="{dur_ms}ms"{begin} repeatCount="{repeat}"/>"#, xml_escape_attr(&android_color_to_svg(from_raw)), xml_escape_attr(&android_color_to_svg(to_raw)))),
        _ => None,
    }
}

fn extract_attr<'a>(tag: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("{key}=\"");
    let idx = tag.find(&needle)?;
    let start = idx + needle.len();
    let end = tag[start..].find('"')?;
    Some(&tag[start..start + end])
}

fn android_color_to_svg(raw: &str) -> String {
    let s = raw.trim();
    if s.len() == 9 && s.starts_with('#') {
        let a = &s[1..3];
        let rgb = &s[3..9];
        if a.eq_ignore_ascii_case("ff") { return format!("#{rgb}"); }
        return format!("#{rgb}{a}");
    }
    s.to_owned()
}

fn rasterize_svg_inner(svg_bytes: &[u8], max_side: u32, fps: u16) -> Result<Vec<u8>, ()> {
    let opts = SvgOptions::default();
    let compiled = compile_svg(svg_bytes, &opts).map_err(|_| ())?;
    if !compiled.is_animated() {
        let (w, h, _, pm) = render_compiled_svg_pixmap(&compiled, max_side, &opts).map_err(|_| ())?;
        return Ok(encode_raw_png_or_apng(w, h, &[pm.into_straight_rgba()], 1, 1));
    }
    let raw_dur = compiled.timeline().suggested_duration();
    let dur = if raw_dur.is_zero() {
        Duration::from_secs(2)
    } else {
        raw_dur.clamp(Duration::from_millis(120), Duration::from_secs(8))
    };
    let nframes = ((dur.as_secs_f64() * f64::from(fps)).round() as u32).clamp(2, 60);
    let delay_num = (dur.as_millis() as f64 / f64::from(nframes)).round().clamp(16.0, 2000.0) as u16;
    let mut frames = Vec::with_capacity(nframes as usize);
    let mut out_w = 0u32;
    let mut out_h = 0u32;
    for i in 0..nframes {
        let t = Duration::from_secs_f64(dur.as_secs_f64() * (f64::from(i) / f64::from(nframes)));
        let (w, h, _, pm) = render_compiled_svg_pixmap_at(&compiled, t, max_side, &opts).map_err(|_| ())?;
        out_w = w;
        out_h = h;
        frames.push(pm.into_straight_rgba());
    }
    Ok(encode_raw_png_or_apng(out_w, out_h, &frames, delay_num, 1000))
}

fn encode_raw_png_or_apng(w: u32, h: u32, frames: &[Vec<u8>], delay_num: u16, delay_den: u16) -> Vec<u8> {
    let mut out = Vec::with_capacity(frames.len() * (w as usize * h as usize * 4 + 512));
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&w.to_be_bytes());
    ihdr[4..8].copy_from_slice(&h.to_be_bytes());
    ihdr[8] = 8;
    ihdr[9] = 6;
    write_chunk(&mut out, *b"IHDR", &ihdr);
    if frames.len() > 1 {
        let mut actl = [0u8; 8];
        actl[0..4].copy_from_slice(&(frames.len() as u32).to_be_bytes());
        write_chunk(&mut out, *b"acTL", &actl);
    }
    let mut seq = 0u32;
    for (idx, rgba) in frames.iter().enumerate() {
        let zlib = zlib_store(w as usize, h as usize, rgba);
        if frames.len() > 1 {
            let mut fctl = [0u8; 26];
            fctl[0..4].copy_from_slice(&seq.to_be_bytes());
            seq += 1;
            fctl[4..8].copy_from_slice(&w.to_be_bytes());
            fctl[8..12].copy_from_slice(&h.to_be_bytes());
            fctl[20..22].copy_from_slice(&delay_num.to_be_bytes());
            fctl[22..24].copy_from_slice(&delay_den.to_be_bytes());
            write_chunk(&mut out, *b"fcTL", &fctl);
        }
        if idx == 0 {
            write_chunk(&mut out, *b"IDAT", &zlib);
        } else {
            let mut fdat = Vec::with_capacity(4 + zlib.len());
            fdat.extend_from_slice(&seq.to_be_bytes());
            seq += 1;
            fdat.extend_from_slice(&zlib);
            write_chunk(&mut out, *b"fdAT", &fdat);
        }
    }
    write_chunk(&mut out, *b"IEND", &[]);
    out
}

fn zlib_store(w: usize, h: usize, rgba: &[u8]) -> Vec<u8> {
    let row = w * 4;
    let mut raw = Vec::with_capacity(h * (1 + row));
    for y in 0..h {
        raw.push(0);
        raw.extend_from_slice(&rgba[y * row..(y + 1) * row]);
    }
    let mut out = Vec::with_capacity(raw.len() + (raw.len() / 65535 + 1) * 5 + 6);
    out.push(0x78);
    out.push(0x01);
    let mut off = 0;
    while off < raw.len() {
        let n = (raw.len() - off).min(65535);
        out.push(u8::from(off + n == raw.len()));
        let n16 = n as u16;
        out.extend_from_slice(&n16.to_le_bytes());
        out.extend_from_slice(&(!n16).to_le_bytes());
        out.extend_from_slice(&raw[off..off + n]);
        off += n;
    }
    let mut s1 = 1u32;
    let mut s2 = 0u32;
    for chunk in raw.chunks(5552) {
        for &b in chunk {
            s1 += u32::from(b);
            s2 += s1;
        }
        s1 %= 65521;
        s2 %= 65521;
    }
    out.extend_from_slice(&((s2 << 16) | s1).to_be_bytes());
    out
}

fn write_chunk(out: &mut Vec<u8>, tag: [u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(&tag);
    out.extend_from_slice(data);
    let mut c = 0xffff_ffffu32;
    for &b in tag.iter().chain(data.iter()) {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xedb8_8320 } else { c >> 1 };
        }
    }
    out.extend_from_slice(&(!c).to_be_bytes());
}
