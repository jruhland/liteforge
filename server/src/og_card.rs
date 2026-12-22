use axum::{
    extract::{Path as AxumPath, Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use std::sync::Arc;

use crate::media::{encode_png_rgba, RgbaImage};
use crate::{pg, AppState};

// ============================================================================
// Pure-Rust Generic OpenGraph WoW Tooltip PNG Card Renderer
// Zero new Cargo dependencies — uses `crate::media::encode_png_rgba`.
// Works natively inside Discord, Slack, iMessage, Bluesky, and X embeds.
// ============================================================================

#[derive(Debug, Clone)]
pub struct OgLine {
    pub text: String,
    pub rgb: [u8; 3],
}

#[derive(Debug, Clone)]
pub struct OgCardSpec {
    pub title: String,
    pub subtitle: String,
    pub badge: String,
    pub footer: String,
    pub accent_rgb: [u8; 3],
    pub lines: Vec<OgLine>,
}

fn quality_rgb(quality: i64) -> [u8; 3] {
    match quality {
        0 => [157, 157, 157], // Poor
        2 => [30, 255, 0],    // Uncommon
        3 => [0, 145, 255],   // Rare (boosted slightly for dark bg)
        4 => [179, 86, 245],  // Epic
        5 => [255, 128, 0],   // Legendary
        _ => [245, 245, 245], // Common
    }
}

fn parse_hex_rgb(hex: &str, fallback: [u8; 3]) -> [u8; 3] {
    let s = hex.trim().trim_start_matches('#');
    if s.len() != 6 {
        return fallback;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok();
    let g = u8::from_str_radix(&s[2..4], 16).ok();
    let b = u8::from_str_radix(&s[4..6], 16).ok();
    match (r, g, b) {
        (Some(r), Some(g), Some(b)) => [r, g, b],
        _ => fallback,
    }
}

fn classify_tooltip_line_rgb(line: &str) -> [u8; 3] {
    let t = line.trim();
    if t.starts_with("Equip:")
        || t.starts_with("Use:")
        || t.starts_with("Chance on hit:")
        || t.starts_with("Set:")
        || t.starts_with('+')
    {
        [30, 255, 0] // WoW green stat/equip effect
    } else if t.starts_with("Item Level")
        || t.starts_with("Sell Price")
        || t.starts_with("Reward:")
        || t.starts_with("Quest Level")
    {
        [255, 209, 0] // WoW gold
    } else if t.starts_with("Binds ") || t == "Unique" || t.starts_with("Requires ") {
        [226, 232, 240]
    } else if t.starts_with('"') {
        [255, 209, 0] // Flavor quote
    } else {
        [214, 220, 230]
    }
}

fn wrap_text(input: &str, max_chars: usize, max_lines: usize) -> Vec<String> {
    let mut out = Vec::new();
    for raw_line in input.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut cur = String::new();
        for word in trimmed.split_whitespace() {
            if cur.is_empty() {
                if word.len() > max_chars {
                    cur.push_str(&word[..max_chars]);
                } else {
                    cur.push_str(word);
                }
            } else if cur.len() + 1 + word.len() <= max_chars {
                cur.push(' ');
                cur.push_str(word);
            } else {
                out.push(cur);
                if out.len() >= max_lines {
                    return out;
                }
                cur = if word.len() > max_chars {
                    word[..max_chars].to_string()
                } else {
                    word.to_string()
                };
            }
        }
        if !cur.is_empty() {
            out.push(cur);
            if out.len() >= max_lines {
                return out;
            }
        }
    }
    out
}

fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b01110, 0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],
        ':' => [0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b00000],
        '.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00110, 0b00110],
        ',' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00100, 0b01000],
        '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        '+' => [0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000],
        '%' => [0b11001, 0b11010, 0b00100, 0b00100, 0b01011, 0b10011, 0b00000],
        '/' => [0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000],
        '(' => [0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010],
        ')' => [0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000],
        '\'' => [0b00100, 0b00100, 0b01000, 0b00000, 0b00000, 0b00000, 0b00000],
        '#' => [0b01010, 0b11111, 0b01010, 0b01010, 0b11111, 0b01010, 0b00000],
        '!' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100],
        '&' => [0b01100, 0b10010, 0b10100, 0b01000, 0b10101, 0b10010, 0b01101],
        '|' | '·' => [0b00000, 0b00000, 0b00100, 0b00100, 0b00100, 0b00000, 0b00000],
        _ => [0b00000; 7],
    }
}

fn set_px(img: &mut RgbaImage, x: i32, y: i32, rgb: [u8; 3], alpha: u8) {
    if x < 0 || y < 0 || x >= img.width as i32 || y >= img.height as i32 {
        return;
    }
    let idx = ((y as u32 * img.width + x as u32) * 4) as usize;
    let a = alpha as f32 / 255.0;
    let inv = 1.0 - a;
    img.data[idx] = (rgb[0] as f32 * a + img.data[idx] as f32 * inv) as u8;
    img.data[idx + 1] = (rgb[1] as f32 * a + img.data[idx + 1] as f32 * inv) as u8;
    img.data[idx + 2] = (rgb[2] as f32 * a + img.data[idx + 2] as f32 * inv) as u8;
    img.data[idx + 3] = 255;
}

fn draw_rect(img: &mut RgbaImage, x: i32, y: i32, w: i32, h: i32, rgb: [u8; 3], alpha: u8) {
    for dy in 0..h {
        for dx in 0..w {
            set_px(img, x + dx, y + dy, rgb, alpha);
        }
    }
}

fn draw_border(img: &mut RgbaImage, x: i32, y: i32, w: i32, h: i32, t: i32, rgb: [u8; 3], alpha: u8) {
    draw_rect(img, x, y, w, t, rgb, alpha);
    draw_rect(img, x, y + h - t, w, t, rgb, alpha);
    draw_rect(img, x, y, t, h, rgb, alpha);
    draw_rect(img, x + w - t, y, t, h, rgb, alpha);
}

fn draw_text(img: &mut RgbaImage, text: &str, x: i32, y: i32, scale: i32, rgb: [u8; 3]) {
    let mut cursor_x = x;
    let max_x = img.width as i32 - 28;
    for ch in text.chars() {
        if cursor_x + 5 * scale > max_x {
            break;
        }
        let g = glyph_5x7(ch);
        for (row_idx, row_bits) in g.iter().enumerate() {
            for col_idx in 0..5 {
                if (row_bits & (1 << (4 - col_idx))) != 0 {
                    // Subtle 1px dark drop shadow
                    draw_rect(
                        img,
                        cursor_x + col_idx * scale + 1,
                        y + row_idx as i32 * scale + 1,
                        scale,
                        scale,
                        [0, 0, 0],
                        180,
                    );
                    draw_rect(
                        img,
                        cursor_x + col_idx * scale,
                        y + row_idx as i32 * scale,
                        scale,
                        scale,
                        rgb,
                        255,
                    );
                }
            }
        }
        cursor_x += 6 * scale;
    }
}

pub fn render_og_card_png(spec: &OgCardSpec) -> Result<Vec<u8>, String> {
    let w: u32 = 1200;
    let h: u32 = 630;
    let mut img = RgbaImage::new(w, h);

    // 1. Dark obsidian WoW background with subtle vertical gradient
    for y in 0..h {
        let t = y as f32 / h as f32;
        let bg = [
            (13.0 + t * 8.0) as u8,
            (15.0 + t * 7.0) as u8,
            (22.0 + t * 10.0) as u8,
        ];
        for x in 0..w {
            let idx = ((y * w + x) * 4) as usize;
            img.data[idx] = bg[0];
            img.data[idx + 1] = bg[1];
            img.data[idx + 2] = bg[2];
            img.data[idx + 3] = 255;
        }
    }

    // 2. Subtle top-left accent glow matching item quality / edition
    for y in 0..240 {
        for x in 0..640 {
            let dx = x as f32 / 640.0;
            let dy = y as f32 / 240.0;
            let d = (dx * dx + dy * dy).sqrt();
            if d < 1.0 {
                let a = ((1.0 - d) * (1.0 - d) * 46.0) as u8;
                set_px(&mut img, x as i32, y as i32, spec.accent_rgb, a);
            }
        }
    }

    // 3. Outer beveled WoW tooltip card frame
    draw_rect(&mut img, 34, 34, w as i32 - 68, h as i32 - 68, [10, 12, 18], 220);
    draw_border(&mut img, 34, 34, w as i32 - 68, h as i32 - 68, 4, spec.accent_rgb, 210);
    draw_border(&mut img, 42, 42, w as i32 - 84, h as i32 - 84, 1, [255, 255, 255], 38);

    // Top quality/accent bar
    draw_rect(&mut img, 38, 38, w as i32 - 76, 8, spec.accent_rgb, 255);

    // 4. Badge pill + Title + Subtitle
    if !spec.badge.trim().is_empty() {
        let badge = spec.badge.to_ascii_uppercase();
        let bw = (badge.len() as i32) * 12 + 28;
        draw_rect(&mut img, 72, 72, bw, 34, spec.accent_rgb, 42);
        draw_border(&mut img, 72, 72, bw, 34, 2, spec.accent_rgb, 185);
        draw_text(&mut img, &badge, 86, 82, 2, spec.accent_rgb);
    }

    let title_lines = wrap_text(&spec.title, 28, 2);
    let mut y_cursor = 128;
    for tl in &title_lines {
        draw_text(&mut img, tl, 72, y_cursor, 5, spec.accent_rgb);
        y_cursor += 46;
    }

    if !spec.subtitle.trim().is_empty() {
        let sub_lines = wrap_text(&spec.subtitle, 56, 1);
        if let Some(sl) = sub_lines.first() {
            draw_text(&mut img, sl, 72, y_cursor + 4, 3, [201, 209, 217]);
            y_cursor += 38;
        }
    }

    // Divider line
    y_cursor += 12;
    draw_rect(&mut img, 72, y_cursor, w as i32 - 144, 2, spec.accent_rgb, 100);
    y_cursor += 26;

    // 5. Tooltip body lines
    for line in spec.lines.iter().take(10) {
        if y_cursor > h as i32 - 96 {
            break;
        }
        draw_text(&mut img, &line.text, 72, y_cursor, 3, line.rgb);
        y_cursor += 30;
    }

    // 6. Footer branding
    draw_rect(&mut img, 72, h as i32 - 86, w as i32 - 144, 1, [255, 255, 255], 36);
    let footer = if spec.footer.trim().is_empty() {
        "LITEFORGE.GG".to_string()
    } else {
        spec.footer.clone()
    };
    draw_text(&mut img, &footer, 72, h as i32 - 68, 2, [197, 155, 69]);

    encode_png_rgba(&img)
}

fn png_response(bytes: Vec<u8>) -> Response {
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "image/png"),
            (header::CACHE_CONTROL, "public, max-age=3600, s-maxage=86400"),
        ],
        bytes,
    )
        .into_response()
}

/// Generic OpenGraph PNG card endpoint: any page can get a rich Discord/Slack embed automatically.
#[derive(Debug, Deserialize)]
pub struct GenericOgQuery {
    pub title: Option<String>,
    pub subtitle: Option<String>,
    pub badge: Option<String>,
    pub accent: Option<String>,
    pub lines: Option<String>,
    pub footer: Option<String>,
}

fn og_card_cache() -> &'static crate::ttl_cache::TtlCache<Vec<u8>> {
    static CACHE: std::sync::OnceLock<crate::ttl_cache::TtlCache<Vec<u8>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| {
        crate::ttl_cache::TtlCache::new(128, std::time::Duration::from_secs(10 * 60))
    })
}

pub async fn get_generic_og_card(Query(q): Query<GenericOgQuery>) -> Response {
    let title = q.title.unwrap_or_else(|| "LiteForge".to_string());
    let subtitle = q.subtitle.unwrap_or_default();
    let badge = q.badge.unwrap_or_else(|| "LITEFORGE".to_string());
    let accent_hex = q.accent.unwrap_or_default();
    let lines_raw = q.lines.unwrap_or_default();
    let footer = q
        .footer
        .unwrap_or_else(|| "LITEFORGE.GG - WOW CODEX & GUIDES".to_string());
    let cache_key = format!("gen|{title}|{subtitle}|{badge}|{accent_hex}|{lines_raw}|{footer}");
    if let Some(cached) = og_card_cache().get(&cache_key) {
        return png_response(cached);
    }
    let accent_rgb = parse_hex_rgb(&accent_hex, [197, 155, 69]);
    let lines: Vec<OgLine> = lines_raw
        .split('|')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .take(10)
        .flat_map(|s| wrap_text(s, 56, 2))
        .take(10)
        .map(|text| {
            let rgb = classify_tooltip_line_rgb(&text);
            OgLine { text, rgb }
        })
        .collect();

    let spec = OgCardSpec {
        title,
        subtitle,
        badge,
        footer,
        accent_rgb,
        lines,
    };
    match render_og_card_png(&spec) {
        Ok(bytes) => {
            og_card_cache().insert(cache_key, bytes.clone());
            png_response(bytes)
        }
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, "OG render failed").into_response(),
    }
}

fn extract_tooltip_lines(data: &serde_json::Value) -> Vec<String> {
    for key in ["tooltip_lines", "tooltip"] {
        if let Some(arr) = data.get(key).and_then(|v| v.as_array()) {
            let lines: Vec<String> = arr
                .iter()
                .filter_map(|v| {
                    v.as_str()
                        .map(String::from)
                        .or_else(|| v.get("text").and_then(|t| t.as_str()).map(String::from))
                })
                .filter(|s| !s.trim().is_empty())
                .collect();
            if !lines.is_empty() {
                return lines;
            }
        }
    }
    if let Some(raw) = data.get("tooltip_json").and_then(|v| v.as_str()) {
        if let Ok(arr) = serde_json::from_str::<Vec<serde_json::Value>>(raw) {
            return arr
                .iter()
                .filter_map(|v| {
                    v.as_str()
                        .map(String::from)
                        .or_else(|| v.get("text").and_then(|t| t.as_str()).map(String::from))
                })
                .filter(|s| !s.trim().is_empty())
                .collect();
        }
    }
    Vec::new()
}

fn data_str<'a>(data: &'a serde_json::Value, key: &str) -> &'a str {
    data.get(key).and_then(|v| v.as_str()).unwrap_or("")
}

fn data_i64(data: &serde_json::Value, key: &str, default: i64) -> i64 {
    data.get(key)
        .and_then(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok())))
        .unwrap_or(default)
}

/// Dedicated Codex entity OpenGraph PNG endpoint backed by Postgres `codex_entries`.
pub async fn get_codex_og_card(
    State(_state): State<Arc<AppState>>,
    AxumPath((flavor, kind, id_png)): AxumPath<(String, String, String)>,
) -> Response {
    let id_str = id_png.trim_end_matches(".png");
    let entity_id: i64 = match id_str.parse() {
        Ok(v) if v > 0 => v,
        _ => return (StatusCode::NOT_FOUND, "Invalid id").into_response(),
    };
    let fl = flavor.to_ascii_lowercase();
    let k = kind.to_ascii_lowercase();
    let cache_key = format!("codex|{fl}|{k}|{entity_id}");
    if let Some(cached) = og_card_cache().get(&cache_key) {
        return png_response(cached);
    }

    let spec = if matches!(k.as_str(), "item" | "spell" | "quest" | "npc" | "object") {
        if let Some(client) = pg::get_client().await {
            let entry_row = client
                .query_opt(
                    "SELECT name, zone_name, data::TEXT
                     FROM codex_entries
                     WHERE flavor = $1 AND entry_type = $2 AND entry_id = $3
                     LIMIT 1",
                    &[&fl, &k, &entity_id],
                )
                .await
                .ok()
                .flatten();

            if let Some(row) = entry_row {
                let name: String = row.get(0);
                let zone_name: String = row.get(1);
                let data_text: String = row.get(2);
                let data: serde_json::Value =
                    serde_json::from_str(&data_text).unwrap_or_else(|_| serde_json::json!({}));

                match k.as_str() {
                    "item" => {
                        let quality = data_i64(&data, "quality", 1);
                        let item_level = data_i64(&data, "item_level", 0);
                        let subtype_label = data_str(&data, "subtype_label");
                        let type_label = data_str(&data, "type_label");
                        let tooltip_lines = extract_tooltip_lines(&data);
                        let mut lines: Vec<OgLine> = Vec::new();
                        for raw in tooltip_lines.iter().take(9) {
                            for wrapped in wrap_text(raw, 56, 2) {
                                let rgb = classify_tooltip_line_rgb(&wrapped);
                                lines.push(OgLine { text: wrapped, rgb });
                            }
                        }
                        if let Ok(Some(mrow)) = client
                            .query_opt(
                                "SELECT close_copper, realm
                                 FROM candles
                                 WHERE flavor = $1 AND item_id = $2
                                 ORDER BY day DESC, last_seen_ts DESC
                                 LIMIT 1",
                                &[&fl, &entity_id],
                            )
                            .await
                        {
                            let latest_copper: i64 = mrow.get(0);
                            let realm: String = mrow.get(1);
                            if latest_copper > 0 {
                                let g = latest_copper / 10_000;
                                let s = (latest_copper % 10_000) / 100;
                                lines.push(OgLine {
                                    text: format!("AH Min: {}g {}s ({})", g, s, realm),
                                    rgb: [255, 209, 0],
                                });
                            }
                        }
                        let subtitle = [
                            if item_level > 0 {
                                format!("Item Level {}", item_level)
                            } else {
                                String::new()
                            },
                            if !subtype_label.is_empty() {
                                subtype_label.to_string()
                            } else {
                                type_label.to_string()
                            },
                        ]
                        .into_iter()
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                        .join(" - ");
                        Some(OgCardSpec {
                            title: name,
                            subtitle,
                            badge: format!("{} ITEM #{}", fl, entity_id),
                            footer: "LITEFORGE.GG - CODEX TOOLTIP".to_string(),
                            accent_rgb: quality_rgb(quality),
                            lines,
                        })
                    }
                    "spell" => {
                        let mut lines: Vec<OgLine> = Vec::new();
                        let meta = [
                            data_str(&data, "cost_text"),
                            data_str(&data, "range_text"),
                            data_str(&data, "cast_time_text"),
                            data_str(&data, "cooldown_text"),
                        ]
                        .into_iter()
                        .filter(|s| !s.trim().is_empty())
                        .collect::<Vec<_>>()
                        .join(" - ");
                        if !meta.is_empty() {
                            lines.push(OgLine {
                                text: meta,
                                rgb: [147, 197, 253],
                            });
                        }
                        let tooltip_lines = extract_tooltip_lines(&data);
                        for raw in tooltip_lines.iter().take(8) {
                            for wrapped in wrap_text(raw, 56, 2) {
                                lines.push(OgLine {
                                    text: wrapped,
                                    rgb: [214, 220, 230],
                                });
                            }
                        }
                        Some(OgCardSpec {
                            title: name,
                            subtitle: [data_str(&data, "class_name"), data_str(&data, "rank_text")]
                                .into_iter()
                                .filter(|s| !s.is_empty())
                                .collect::<Vec<_>>()
                                .join(" - "),
                            badge: format!("{} SPELL #{}", fl, entity_id),
                            footer: "LITEFORGE.GG - CODEX SPELL".to_string(),
                            accent_rgb: [56, 189, 248],
                            lines,
                        })
                    }
                    "quest" => {
                        let mut lines: Vec<OgLine> = Vec::new();
                        let objectives = data_str(&data, "objectives");
                        if !objectives.is_empty() {
                            for wrapped in wrap_text(objectives, 56, 5) {
                                lines.push(OgLine {
                                    text: wrapped,
                                    rgb: [226, 232, 240],
                                });
                            }
                        }
                        let xp_reward = data_i64(&data, "xp_reward", 0);
                        let money_copper = data_i64(&data, "money_copper", 0);
                        if xp_reward > 0 || money_copper > 0 {
                            let g = money_copper / 10_000;
                            let s = (money_copper % 10_000) / 100;
                            lines.push(OgLine {
                                text: format!("Reward: {} XP - {}g {}s", xp_reward, g, s),
                                rgb: [255, 209, 0],
                            });
                        }
                        let quest_level = data_i64(&data, "quest_level", 0);
                        Some(OgCardSpec {
                            title: name,
                            subtitle: format!("Level {} Quest - {}", quest_level, zone_name),
                            badge: format!("{} QUEST #{}", fl, entity_id),
                            footer: "LITEFORGE.GG - CODEX QUEST".to_string(),
                            accent_rgb: [245, 197, 66],
                            lines,
                        })
                    }
                    "npc" => {
                        let kill_samples = data_i64(&data, "kill_samples", 0);
                        let min_level = data_i64(&data, "min_level", 0);
                        let max_level = data_i64(&data, "max_level", 0);
                        let creature_type = data_str(&data, "creature_type");
                        let sub_name = data_str(&data, "sub_name");
                        let mut lines: Vec<OgLine> = vec![OgLine {
                            text: format!("Zone: {}", zone_name),
                            rgb: [226, 232, 240],
                        }];
                        if kill_samples > 0 {
                            lines.push(OgLine {
                                text: format!("Observed Kills: {}", kill_samples),
                                rgb: [147, 197, 253],
                            });
                        }
                        if let Ok(loot_rows) = client
                            .query(
                                "SELECT i.name,
                                        CASE WHEN COALESCE(i.data->>'quality', '') ~ '^[0-9]+$'
                                             THEN (i.data->>'quality')::bigint ELSE 1 END,
                                        e.count,
                                        e.samples
                                 FROM codex_edges e
                                 JOIN codex_entries i
                                   ON i.flavor = e.flavor
                                  AND i.entry_type = 'item'
                                  AND i.entry_id = e.to_id
                                 WHERE e.flavor = $1
                                   AND e.from_type = 'npc'
                                   AND e.from_id = $2
                                   AND e.rel = 'drops'
                                   AND e.to_type = 'item'
                                 ORDER BY e.count DESC
                                 LIMIT 6",
                                &[&fl, &entity_id],
                            )
                            .await
                        {
                            for lr in loot_rows {
                                let item_name: String = lr.get(0);
                                let quality: i64 = lr.get(1);
                                let count: i64 = lr.get(2);
                                let samples: i64 = lr.get(3);
                                let denom = if samples > 0 { samples } else { kill_samples };
                                let pct = if denom > 0 {
                                    format!("{:.1}%", ((count as f64 / denom as f64) * 100.0).min(100.0))
                                } else {
                                    "?".into()
                                };
                                lines.push(OgLine {
                                    text: format!("{} ({})", item_name, pct),
                                    rgb: quality_rgb(quality),
                                });
                            }
                        }
                        Some(OgCardSpec {
                            title: name,
                            subtitle: format!(
                                "Level {} {}{}",
                                if max_level > 0 { max_level } else { min_level },
                                if !creature_type.is_empty() {
                                    creature_type
                                } else {
                                    "NPC"
                                },
                                if !sub_name.is_empty() {
                                    format!(" - {}", sub_name)
                                } else {
                                    String::new()
                                }
                            ),
                            badge: format!("{} NPC #{}", fl, entity_id),
                            footer: "LITEFORGE.GG - CODEX NPC".to_string(),
                            accent_rgb: [239, 68, 68],
                            lines,
                        })
                    }
                    "object" => {
                        let object_type = data_str(&data, "object_type");
                        let open_samples = data_i64(&data, "open_samples", 0);
                        let mut lines: Vec<OgLine> = vec![OgLine {
                            text: format!("Zone: {}", zone_name),
                            rgb: [226, 232, 240],
                        }];
                        if let Ok(loot_rows) = client
                            .query(
                                "SELECT i.name,
                                        CASE WHEN COALESCE(i.data->>'quality', '') ~ '^[0-9]+$'
                                             THEN (i.data->>'quality')::bigint ELSE 1 END,
                                        e.count,
                                        e.samples
                                 FROM codex_edges e
                                 JOIN codex_entries i
                                   ON i.flavor = e.flavor
                                  AND i.entry_type = 'item'
                                  AND i.entry_id = e.to_id
                                 WHERE e.flavor = $1
                                   AND e.from_type = 'object'
                                   AND e.from_id = $2
                                   AND e.rel = 'drops'
                                   AND e.to_type = 'item'
                                 ORDER BY e.count DESC
                                 LIMIT 6",
                                &[&fl, &entity_id],
                            )
                            .await
                        {
                            for lr in loot_rows {
                                let item_name: String = lr.get(0);
                                let quality: i64 = lr.get(1);
                                let count: i64 = lr.get(2);
                                let samples: i64 = lr.get(3);
                                let denom = if samples > 0 { samples } else { open_samples };
                                let pct = if denom > 0 {
                                    format!("{:.1}%", ((count as f64 / denom as f64) * 100.0).min(100.0))
                                } else {
                                    "?".into()
                                };
                                lines.push(OgLine {
                                    text: format!("{} ({})", item_name, pct),
                                    rgb: quality_rgb(quality),
                                });
                            }
                        }
                        Some(OgCardSpec {
                            title: name,
                            subtitle: format!("{} - {} opens", object_type, open_samples),
                            badge: format!("{} OBJECT #{}", fl, entity_id),
                            footer: "LITEFORGE.GG - CODEX OBJECT".to_string(),
                            accent_rgb: [34, 197, 94],
                            lines,
                        })
                    }
                    _ => None,
                }
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };

    let final_spec = spec.unwrap_or_else(|| OgCardSpec {
        title: format!("{} #{}", k.to_ascii_uppercase(), entity_id),
        subtitle: "LiteForge Codex Database".to_string(),
        badge: format!("{} {}", fl, k),
        footer: "LITEFORGE.GG".to_string(),
        accent_rgb: [197, 155, 69],
        lines: vec![],
    });

    match render_og_card_png(&final_spec) {
        Ok(bytes) => {
            og_card_cache().insert(cache_key, bytes.clone());
            png_response(bytes)
        }
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, "OG render failed").into_response(),
    }
}

/// OpenGraph PNG card for public Guild Profiles (`/api/v1/og/guild/{flavor}/{slug}.png`).
pub async fn get_guild_og_card(
    State(_state): State<Arc<AppState>>,
    AxumPath((flavor, slug_png)): AxumPath<(String, String)>,
) -> Response {
    let slug = slug_png.trim().trim_end_matches(".png").to_ascii_lowercase();
    let fl = flavor.trim().to_ascii_lowercase();
    let cache_key = format!("guild|{fl}|{slug}");
    if let Some(cached) = og_card_cache().get(&cache_key) {
        return png_response(cached);
    }

    let spec = if let Some(client) = pg::get_client().await {
        if let Ok(Some(row)) = client
            .query_opt(
                "SELECT name, realm, faction, kind FROM guilds WHERE flavor = $1 AND slug = $2 LIMIT 1",
                &[&fl, &slug],
            )
            .await
        {
            let name: String = row.get(0);
            let realm: String = row.get(1);
            let faction: String = row.get(2);
            let kind: String = row.get(3);
            let roster_count: i64 = client
                .query_one(
                    "SELECT COUNT(*)::BIGINT FROM armory_characters WHERE flavor = $1 AND LOWER(guild_name) = LOWER($2)",
                    &[&fl, &name],
                )
                .await
                .map(|r| r.get(0))
                .unwrap_or(0);
            let reports_count: i64 = client
                .query_one(
                    "SELECT COUNT(*)::BIGINT FROM log_reports r JOIN guilds g ON g.id = r.guild_id WHERE g.flavor = $1 AND g.slug = $2",
                    &[&fl, &slug],
                )
                .await
                .map(|r| r.get(0))
                .unwrap_or(0);
            let mut lines = vec![OgLine {
                text: format!("Realm: {realm} - {faction}"),
                rgb: [226, 232, 240],
            }];
            if roster_count > 0 {
                lines.push(OgLine {
                    text: format!("Indexed Armory Roster: {roster_count} characters"),
                    rgb: [147, 197, 253],
                });
            }
            if reports_count > 0 {
                lines.push(OgLine {
                    text: format!("Uploaded Raid Logs: {reports_count} reports"),
                    rgb: [255, 209, 0],
                });
            }
            Some(OgCardSpec {
                title: name,
                subtitle: format!("{} - {}", kind.to_ascii_uppercase(), realm),
                badge: format!("{} GUILD", fl.to_ascii_uppercase()),
                footer: "LITEFORGE.GG - GUILD PROFILE".to_string(),
                accent_rgb: [197, 155, 69],
                lines,
            })
        } else {
            None
        }
    } else {
        None
    };

    let final_spec = spec.unwrap_or_else(|| OgCardSpec {
        title: slug.clone(),
        subtitle: "LiteForge Guild Profile".to_string(),
        badge: format!("{} GUILD", fl.to_ascii_uppercase()),
        footer: "LITEFORGE.GG".to_string(),
        accent_rgb: [197, 155, 69],
        lines: vec![],
    });
    match render_og_card_png(&final_spec) {
        Ok(bytes) => {
            og_card_cache().insert(cache_key, bytes.clone());
            png_response(bytes)
        }
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, "OG render failed").into_response(),
    }
}

/// OpenGraph PNG card for Armory Characters (`/api/v1/og/character/{flavor}/{realm}/{name}.png`).
pub async fn get_character_og_card(
    State(_state): State<Arc<AppState>>,
    AxumPath((flavor, realm, name_png)): AxumPath<(String, String, String)>,
) -> Response {
    let name = name_png.trim().trim_end_matches(".png").to_string();
    let realm_clean = realm.trim().to_ascii_lowercase();
    let fl = flavor.trim().to_ascii_lowercase();
    let cache_key = format!("char|{fl}|{realm_clean}|{}", name.to_ascii_lowercase());
    if let Some(cached) = og_card_cache().get(&cache_key) {
        return png_response(cached);
    }

    let spec = if let Some(client) = pg::get_client().await {
        if let Ok(Some(row)) = client
            .query_opt(
                "SELECT name, realm, level, race, class_name, spec_name, guild_name, avg_item_level
                 FROM armory_characters
                 WHERE flavor = $1 AND (LOWER(realm_slug) = $2 OR LOWER(realm) = $2) AND name_lower = LOWER($3)
                 ORDER BY avg_item_level DESC, synced_at DESC
                 LIMIT 1",
                &[&fl, &realm_clean, &name],
            )
            .await
        {
            let cname: String = row.get(0);
            let crealm: String = row.get(1);
            let lvl: i32 = row.get(2);
            let race: String = row.get(3);
            let cls: String = row.get(4);
            let spec_name: String = row.get(5);
            let guild: String = row.get(6);
            let ilvl: i32 = row.get(7);
            let mut lines = vec![OgLine {
                text: format!("Level {lvl} {race} {spec_name} {cls}"),
                rgb: [226, 232, 240],
            }];
            if ilvl > 0 {
                lines.push(OgLine {
                    text: format!("Average Item Level: {ilvl}"),
                    rgb: [255, 209, 0],
                });
            }
            if !guild.is_empty() {
                lines.push(OgLine {
                    text: format!("<{guild}> - {crealm}"),
                    rgb: [147, 197, 253],
                });
            }
            Some(OgCardSpec {
                title: cname,
                subtitle: format!("{crealm} - {cls}"),
                badge: format!("{} ARMORY", fl.to_ascii_uppercase()),
                footer: "LITEFORGE.GG - ARMORY PROFILE".to_string(),
                accent_rgb: [56, 189, 248],
                lines,
            })
        } else {
            None
        }
    } else {
        None
    };

    let final_spec = spec.unwrap_or_else(|| OgCardSpec {
        title: name,
        subtitle: format!("{} - LiteForge Armory", realm),
        badge: format!("{} ARMORY", fl.to_ascii_uppercase()),
        footer: "LITEFORGE.GG".to_string(),
        accent_rgb: [56, 189, 248],
        lines: vec![],
    });
    match render_og_card_png(&final_spec) {
        Ok(bytes) => {
            og_card_cache().insert(cache_key, bytes.clone());
            png_response(bytes)
        }
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, "OG render failed").into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_valid_wow_tooltip_png_card() {
        let spec = OgCardSpec {
            title: "Thunderfury, Blessed Blade".to_string(),
            subtitle: "Item Level 80 - One-Hand Sword".to_string(),
            badge: "FOREVER ITEM #19019".to_string(),
            footer: "LITEFORGE.GG - CODEX TOOLTIP".to_string(),
            accent_rgb: quality_rgb(5),
            lines: vec![
                OgLine {
                    text: "Binds when picked up".to_string(),
                    rgb: classify_tooltip_line_rgb("Binds when picked up"),
                },
                OgLine {
                    text: "44 - 115 Damage   Speed 1.90".to_string(),
                    rgb: [226, 232, 240],
                },
                OgLine {
                    text: "+5 Agility   +8 Stamina".to_string(),
                    rgb: classify_tooltip_line_rgb("+5 Agility"),
                },
                OgLine {
                    text: "Equip: Blasts enemies with lightning.".to_string(),
                    rgb: classify_tooltip_line_rgb("Equip: Blasts"),
                },
            ],
        };
        let bytes = render_og_card_png(&spec).unwrap();
        assert!(bytes.len() > 2000);
        assert_eq!(&bytes[0..8], b"\x89PNG\r\n\x1a\n");
    }
}
