//! Declarative Animated SVG (SMIL + CSS `@keyframes`) & Android `<animated-vector>` rasterization
//! powered by upstream `rune-svg` (`animated` feature, anomalyco/rune#13832).
//!
//! Renders deterministic RGBA frames into a standard PNG / APNG container so Blood's native
//! `libskissa_png.a` engine can compress them into ultra-compact APNG, Animated GIF, WebP, or JPEG.

use rune_svg_anim::{SvgOptions, compile_svg, render_compiled_svg_pixmap, render_compiled_svg_pixmap_at};
use std::time::Duration;

/// Fast check for whether raw SVG bytes contain declarative SMIL or CSS `@keyframes` animations.
pub fn is_animated_svg(bytes: &[u8]) -> bool {
    compile_svg(bytes, &SvgOptions::default())
        .map(|c| c.is_animated())
        .unwrap_or(false)
}

/// Detect Android `<animated-vector>` XML (inline aapt drawable + objectAnimator targets).
pub fn is_animated_avd(bytes: &[u8]) -> bool {
    let Ok(head) = std::str::from_utf8(&bytes[..bytes.len().min(2048)]) else {
        return false;
    };
    let lo = head.to_ascii_lowercase();
    lo.contains("<animated-vector") && lo.contains("android")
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

/// Translate a self-contained Android `<animated-vector>` XML (using `<aapt:attr>`) into a
/// declarative SMIL-animated `<svg>` that `rune-svg` (`animated`) can sample deterministically.
pub fn animated_avd_to_svg(xml: &[u8]) -> Result<Vec<u8>, String> {
    if xml.len() > MAX_VECTOR_BYTES {
        return Err("Animated AVD exceeds 16 MiB budget".to_owned());
    }
    let text = std::str::from_utf8(xml).map_err(|_| "Animated AVD is not valid UTF-8".to_owned())?;

    // Extract the embedded `<vector ...>...</vector>`
    let vec_start = text
        .find("<vector")
        .ok_or_else(|| "Animated AVD missing embedded <vector> drawable".to_owned())?;
    let vec_end = text[vec_start..]
        .find("</vector>")
        .map(|i| vec_start + i + "</vector>".len())
        .ok_or_else(|| "Animated AVD missing closing </vector>".to_owned())?;
    let vector_xml = &text[vec_start..vec_end];

    let vw = sanitize_num_attr(extract_attr(vector_xml, "android:viewportWidth").unwrap_or("24"), "24");
    let vh = sanitize_num_attr(extract_attr(vector_xml, "android:viewportHeight").unwrap_or("24"), "24");

    // Collect `<target android:name="..."> ... <objectAnimator .../> ... </target>` animations
    let mut anims_by_target: Vec<(String, Vec<String>)> = Vec::new();
    let mut search = &text[vec_end..];
    while let Some(t_start) = search.find("<target") {
        if anims_by_target.len() >= MAX_TARGETS {
            break;
        }
        let rest = &search[t_start..];
        let Some(t_end_rel) = rest.find("</target>") else {
            break;
        };
        let target_block = &rest[..t_end_rel];
        if let Some(target_name) = extract_attr(target_block, "android:name") {
            let mut smil_nodes = Vec::new();
            let mut oa_scan = target_block;
            while let Some(oa_pos) = oa_scan.find("<objectAnimator") {
                if smil_nodes.len() >= 32 {
                    break;
                }
                let oa_rest = &oa_scan[oa_pos..];
                let Some(oa_end) = oa_rest.find('>') else {
                    break;
                };
                let oa_tag = &oa_rest[..=oa_end];
                if let Some(smil) = object_animator_to_smil(oa_tag) {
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

    // Build SVG preserving named `<group>` and `<path>` elements so SMIL elements attach directly.
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{vw}" height="{vh}" viewBox="0 0 {vw} {vh}">"#
    );

    // Simple structural pass over `<group>`, `</group>`, and `<path .../>` inside `<vector>`
    let mut cursor = vector_xml;
    let mut group_stack: Vec<Option<String>> = Vec::new();
    while let Some(lt) = cursor.find('<') {
        let rest = &cursor[lt..];
        let Some(gt) = rest.find('>') else { break };
        let tag = &rest[..=gt];
        if tag.starts_with("<group") {
            let name = extract_attr(tag, "android:name").map(str::to_owned);
            let px = sanitize_num_attr(extract_attr(tag, "android:pivotX").unwrap_or("0"), "0");
            let py = sanitize_num_attr(extract_attr(tag, "android:pivotY").unwrap_or("0"), "0");
            let rot = extract_attr(tag, "android:rotation").map(|r| sanitize_num_attr(r, "0"));
            let tx = extract_attr(tag, "android:translateX").map(|v| sanitize_num_attr(v, "0"));
            let ty = extract_attr(tag, "android:translateY").map(|v| sanitize_num_attr(v, "0"));
            svg.push_str("<g");
            if let Some(ref n) = name {
                svg.push_str(&format!(r#" id="{}""#, xml_escape_attr(n)));
            }
            let mut tf = String::new();
            if tx.is_some() || ty.is_some() {
                tf.push_str(&format!(
                    "translate({} {}) ",
                    tx.as_deref().unwrap_or("0"),
                    ty.as_deref().unwrap_or("0")
                ));
            }
            if let Some(ref r) = rot {
                tf.push_str(&format!("rotate({r} {px} {py})"));
            }
            if !tf.is_empty() {
                svg.push_str(&format!(r#" transform="{}""#, tf.trim()));
            }
            svg.push('>');
            if let Some(ref n) = name {
                attach_target_smil(&mut svg, n, &px, &py, &anims_by_target);
            }
            if tag.ends_with("/>") {
                svg.push_str("</g>");
            } else {
                group_stack.push(name);
            }
        } else if tag.starts_with("</group") {
            let _ = group_stack.pop();
            svg.push_str("</g>");
        } else if tag.starts_with("<path") {
            let name = extract_attr(tag, "android:name");
            let d = xml_escape_attr(extract_attr(tag, "android:pathData").unwrap_or(""));
            let fill = xml_escape_attr(
                &extract_attr(tag, "android:fillColor")
                    .map(android_color_to_svg)
                    .unwrap_or_else(|| "none".to_owned()),
            );
            let stroke = extract_attr(tag, "android:strokeColor")
                .map(|c| xml_escape_attr(&android_color_to_svg(c)));
            let sw = extract_attr(tag, "android:strokeWidth").map(|w| sanitize_num_attr(w, "1"));
            let fill_alpha =
                extract_attr(tag, "android:fillAlpha").map(|a| sanitize_num_attr(a, "1"));
            svg.push_str(&format!(r#"<path d="{d}" fill="{fill}""#));
            if let Some(n) = name {
                svg.push_str(&format!(r#" id="{}""#, xml_escape_attr(n)));
            }
            if let Some(sc) = stroke {
                svg.push_str(&format!(r#" stroke="{sc}""#));
            }
            if let Some(w) = sw {
                svg.push_str(&format!(r#" stroke-width="{w}""#));
            }
            if let Some(fa) = fill_alpha {
                svg.push_str(&format!(r#" fill-opacity="{fa}""#));
            }
            if let Some(n) = name
                && anims_by_target.iter().any(|(k, _)| k == n)
            {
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

fn attach_target_smil(
    svg: &mut String,
    target_name: &str,
    pivot_x: &str,
    pivot_y: &str,
    anims_by_target: &[(String, Vec<String>)],
) {
    for (name, nodes) in anims_by_target {
        if name == target_name {
            for node in nodes {
                svg.push_str(
                    &node
                        .replace("__PX__", pivot_x)
                        .replace("__PY__", pivot_y),
                );
            }
        }
    }
}

fn object_animator_to_smil(tag: &str) -> Option<String> {
    let prop = extract_attr(tag, "android:propertyName")?;
    let from_raw = extract_attr(tag, "android:valueFrom")?;
    let to_raw = extract_attr(tag, "android:valueTo")?;
    let dur_ms: u64 = extract_attr(tag, "android:duration")
        .and_then(|s| s.parse().ok())
        .unwrap_or(1000)
        .clamp(16, 60_000);
    let delay_ms: u64 = extract_attr(tag, "android:startOffset")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
        .min(60_000);
    let repeat = match extract_attr(tag, "android:repeatCount") {
        Some("-1") | Some("infinite") => "indefinite".to_owned(),
        Some(n) if n.parse::<u32>().is_ok() => (n.parse::<u32>().unwrap_or(0).min(100) + 1).to_string(),
        _ => "indefinite".to_owned(),
    };
    let begin = if delay_ms > 0 {
        format!(r#" begin="{delay_ms}ms""#)
    } else {
        String::new()
    };
    let from = sanitize_num_attr(from_raw, "0");
    let to = sanitize_num_attr(to_raw, "0");

    match prop {
        "rotation" => Some(format!(
            r#"<animateTransform attributeName="transform" type="rotate" from="{from} __PX__ __PY__" to="{to} __PX__ __PY__" dur="{dur_ms}ms"{begin} repeatCount="{repeat}"/>"#
        )),
        "scaleX" | "scaleY" => Some(format!(
            r#"<animateTransform attributeName="transform" type="scale" from="{from}" to="{to}" dur="{dur_ms}ms"{begin} repeatCount="{repeat}" additive="sum"/>"#
        )),
        "translateX" => Some(format!(
            r#"<animateTransform attributeName="transform" type="translate" from="{from} 0" to="{to} 0" dur="{dur_ms}ms"{begin} repeatCount="{repeat}" additive="sum"/>"#
        )),
        "translateY" => Some(format!(
            r#"<animateTransform attributeName="transform" type="translate" from="0 {from}" to="0 {to}" dur="{dur_ms}ms"{begin} repeatCount="{repeat}" additive="sum"/>"#
        )),
        "alpha" => Some(format!(
            r#"<animate attributeName="opacity" from="{from}" to="{to}" dur="{dur_ms}ms"{begin} repeatCount="{repeat}"/>"#
        )),
        "fillAlpha" => Some(format!(
            r#"<animate attributeName="fill-opacity" from="{from}" to="{to}" dur="{dur_ms}ms"{begin} repeatCount="{repeat}"/>"#
        )),
        "strokeAlpha" => Some(format!(
            r#"<animate attributeName="stroke-opacity" from="{from}" to="{to}" dur="{dur_ms}ms"{begin} repeatCount="{repeat}"/>"#
        )),
        "fillColor" => Some(format!(
            r#"<animate attributeName="fill" from="{}" to="{}" dur="{dur_ms}ms"{begin} repeatCount="{repeat}"/>"#,
            xml_escape_attr(&android_color_to_svg(from_raw)),
            xml_escape_attr(&android_color_to_svg(to_raw))
        )),
        "strokeColor" => Some(format!(
            r#"<animate attributeName="stroke" from="{}" to="{}" dur="{dur_ms}ms"{begin} repeatCount="{repeat}"/>"#,
            xml_escape_attr(&android_color_to_svg(from_raw)),
            xml_escape_attr(&android_color_to_svg(to_raw))
        )),
        _ => None,
    }
}

fn extract_attr<'a>(tag: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("{key}=\"");
    let idx = tag.find(&needle)?;
    let val_start = idx + needle.len();
    let end = tag[val_start..].find('"')?;
    Some(&tag[val_start..val_start + end])
}

fn android_color_to_svg(raw: &str) -> String {
    let s = raw.trim();
    if s.len() == 9 && s.starts_with('#') {
        let a = &s[1..3];
        let rgb = &s[3..9];
        if a.eq_ignore_ascii_case("ff") {
            return format!("#{rgb}");
        }
        return format!("#{rgb}{a}");
    }
    s.to_owned()
}

pub struct RasterizedVector {
    pub png_or_apng: Vec<u8>,
}

/// Deterministically rasterize a static or declarative-animated SVG via `rune-svg` (`animated`).
/// - Static SVGs return a single-frame RGBA PNG.
/// - Animated SVGs (SMIL / CSS `@keyframes`) sample `fps` frames over `timeline.suggested_duration()`
///   and return a valid multi-frame APNG ready for Blood's `libskissa_png.a` compressor/converter!
pub fn rasterize_svg(svg_bytes: &[u8], max_side: u32, fps: u16) -> Result<RasterizedVector, String> {
    let opts = SvgOptions::default();
    let compiled = compile_svg(svg_bytes, &opts).map_err(|e| format!("SVG compile error: {e}"))?;

    if !compiled.is_animated() {
        let (w, h, _, pm) = render_compiled_svg_pixmap(&compiled, max_side, &opts)
            .map_err(|e| format!("SVG render error: {e}"))?;
        let rgba = pm.into_straight_rgba();
        let png = encode_raw_png_or_apng(w, h, &[rgba], 1, 1);
        return Ok(RasterizedVector { png_or_apng: png });
    }

    let timeline = compiled.timeline();
    let raw_dur = timeline.suggested_duration();
    let dur = if raw_dur.is_zero() {
        Duration::from_secs(2)
    } else {
        raw_dur.clamp(Duration::from_millis(120), Duration::from_secs(8))
    };
    let fps = fps.clamp(8, 30);
    let raw_frames = ((dur.as_secs_f64() * f64::from(fps)).round() as u32).clamp(2, 72);
    let delay_num = (dur.as_millis() as f64 / f64::from(raw_frames)).round().clamp(16.0, 2000.0) as u16;
    let delay_den = 1000u16;

    let mut frames = Vec::with_capacity(raw_frames as usize);
    let mut out_w = 0u32;
    let mut out_h = 0u32;
    for i in 0..raw_frames {
        let t_secs = dur.as_secs_f64() * (f64::from(i) / f64::from(raw_frames));
        let (w, h, _, pm) = render_compiled_svg_pixmap_at(
            &compiled,
            Duration::from_secs_f64(t_secs),
            max_side,
            &opts,
        )
        .map_err(|e| format!("Animated SVG frame {i} render error: {e}"))?;
        out_w = w;
        out_h = h;
        frames.push(pm.into_straight_rgba());
    }

    let apng = encode_raw_png_or_apng(out_w, out_h, &frames, delay_num, delay_den);
    Ok(RasterizedVector { png_or_apng: apng })
}

/// Minimal zero-dependency raw RGBA PNG / APNG writer using uncompressed zlib store blocks.
/// The resulting stream is immediately fed into Blood's `libskissa_png.a` for full optimization
/// (dirty rects, wildcard masking, cross-frame TSP, Zopfli-grade DEFLATE, or Animated GIF LZW).
fn encode_raw_png_or_apng(
    w: u32,
    h: u32,
    frames: &[Vec<u8>],
    delay_num: u16,
    delay_den: u16,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(frames.len() * (w as usize * h as usize * 4 + 1024));
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");

    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&w.to_be_bytes());
    ihdr[4..8].copy_from_slice(&h.to_be_bytes());
    ihdr[8] = 8; // 8-bit
    ihdr[9] = 6; // RGBA
    write_png_chunk(&mut out, *b"IHDR", &ihdr);

    if frames.len() > 1 {
        let mut actl = [0u8; 8];
        actl[0..4].copy_from_slice(&(frames.len() as u32).to_be_bytes());
        actl[4..8].copy_from_slice(&0u32.to_be_bytes()); // infinite loop
        write_png_chunk(&mut out, *b"acTL", &actl);
    }

    let mut seq = 0u32;
    for (idx, rgba) in frames.iter().enumerate() {
        let zlib = zlib_store_rgba(w as usize, h as usize, rgba);
        if frames.len() > 1 {
            let mut fctl = [0u8; 26];
            fctl[0..4].copy_from_slice(&seq.to_be_bytes());
            seq += 1;
            fctl[4..8].copy_from_slice(&w.to_be_bytes());
            fctl[8..12].copy_from_slice(&h.to_be_bytes());
            fctl[12..16].copy_from_slice(&0u32.to_be_bytes()); // x_offset
            fctl[16..20].copy_from_slice(&0u32.to_be_bytes()); // y_offset
            fctl[20..22].copy_from_slice(&delay_num.to_be_bytes());
            fctl[22..24].copy_from_slice(&delay_den.to_be_bytes());
            fctl[24] = 0; // DISPOSE_OP_NONE
            fctl[25] = 0; // BLEND_OP_SOURCE
            write_png_chunk(&mut out, *b"fcTL", &fctl);
        }
        if idx == 0 {
            write_png_chunk(&mut out, *b"IDAT", &zlib);
        } else {
            let mut fdat = Vec::with_capacity(4 + zlib.len());
            fdat.extend_from_slice(&seq.to_be_bytes());
            seq += 1;
            fdat.extend_from_slice(&zlib);
            write_png_chunk(&mut out, *b"fdAT", &fdat);
        }
    }

    write_png_chunk(&mut out, *b"IEND", &[]);
    out
}

fn zlib_store_rgba(w: usize, h: usize, rgba: &[u8]) -> Vec<u8> {
    let row_bytes = w * 4;
    let raw_len = h * (1 + row_bytes);
    let mut raw = Vec::with_capacity(raw_len);
    for y in 0..h {
        raw.push(0); // Filter None
        let start = y * row_bytes;
        raw.extend_from_slice(&rgba[start..start + row_bytes]);
    }

    let mut out = Vec::with_capacity(raw.len() + (raw.len() / 65535 + 1) * 5 + 6);
    out.push(0x78); // CMF
    out.push(0x01); // FLG (valid FCHECK)

    let mut offset = 0usize;
    while offset < raw.len() {
        let chunk_len = (raw.len() - offset).min(65535);
        let is_final = offset + chunk_len == raw.len();
        out.push(u8::from(is_final));
        let len16 = chunk_len as u16;
        out.extend_from_slice(&len16.to_le_bytes());
        out.extend_from_slice(&(!len16).to_le_bytes());
        out.extend_from_slice(&raw[offset..offset + chunk_len]);
        offset += chunk_len;
    }

    let adler = adler32(&raw);
    out.extend_from_slice(&adler.to_be_bytes());
    out
}

fn adler32(data: &[u8]) -> u32 {
    let mut s1: u32 = 1;
    let mut s2: u32 = 0;
    for chunk in data.chunks(5552) {
        for &b in chunk {
            s1 += u32::from(b);
            s2 += s1;
        }
        s1 %= 65521;
        s2 %= 65521;
    }
    (s2 << 16) | s1
}

fn crc32(tag: &[u8; 4], data: &[u8]) -> u32 {
    let mut c: u32 = 0xffff_ffff;
    for &b in tag.iter().chain(data.iter()) {
        c ^= u32::from(b);
        for _ in 0..8 {
            if c & 1 != 0 {
                c = (c >> 1) ^ 0xedb8_8320;
            } else {
                c >>= 1;
            }
        }
    }
    !c
}

fn write_png_chunk(out: &mut Vec<u8>, tag: [u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(&tag);
    out.extend_from_slice(data);
    out.extend_from_slice(&crc32(&tag, data).to_be_bytes());
}
