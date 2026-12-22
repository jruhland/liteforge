use axum::{
    extract::{Path as AxumPath, Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Redirect, Response},
};
use flate2::{write::ZlibEncoder, Compression};
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use tokio::sync::RwLock;

use crate::AppState;

// ============================================================================
// Pure-Rust WoW BLP2 Texture Decoder (Paletted, DXT1, DXT3, DXT5, Raw BGRA)
// & Zero-Dependency PNG Encoder (via flate2 Zlib)
// ============================================================================

pub struct RgbaImage {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>, // width * height * 4 (RGBA8)
}

impl RgbaImage {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            data: vec![0u8; (width as usize) * (height as usize) * 4],
        }
    }

    pub fn blit(&mut self, src: &RgbaImage, dst_x: u32, dst_y: u32) {
        if dst_x >= self.width || dst_y >= self.height {
            return;
        }
        let copy_w = src.width.min(self.width - dst_x) as usize;
        let copy_h = src.height.min(self.height - dst_y) as usize;
        for row in 0..copy_h {
            let src_off = row * (src.width as usize) * 4;
            let dst_off = ((dst_y as usize + row) * (self.width as usize) + (dst_x as usize)) * 4;
            self.data[dst_off..dst_off + copy_w * 4]
                .copy_from_slice(&src.data[src_off..src_off + copy_w * 4]);
        }
    }
}

fn read_u32_le(buf: &[u8], off: usize) -> Option<u32> {
    let slice = buf.get(off..off + 4)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn rgb565_to_rgb8(c: u16) -> [u8; 3] {
    let r5 = ((c >> 11) & 0x1f) as u32;
    let g6 = ((c >> 5) & 0x3f) as u32;
    let b5 = (c & 0x1f) as u32;
    [
        ((r5 * 255 + 15) / 31) as u8,
        ((g6 * 255 + 31) / 63) as u8,
        ((b5 * 255 + 15) / 31) as u8,
    ]
}

fn decode_dxt_color_block(block: &[u8], dxt1_alpha_punchthrough: bool) -> [[u8; 4]; 16] {
    let c0 = u16::from_le_bytes([block[0], block[1]]);
    let c1 = u16::from_le_bytes([block[2], block[3]]);
    let rgb0 = rgb565_to_rgb8(c0);
    let rgb1 = rgb565_to_rgb8(c1);

    let mut palette = [[0u8; 4]; 4];
    palette[0] = [rgb0[0], rgb0[1], rgb0[2], 255];
    palette[1] = [rgb1[0], rgb1[1], rgb1[2], 255];

    if !dxt1_alpha_punchthrough || c0 > c1 {
        palette[2] = [
            ((2 * rgb0[0] as u16 + rgb1[0] as u16 + 1) / 3) as u8,
            ((2 * rgb0[1] as u16 + rgb1[1] as u16 + 1) / 3) as u8,
            ((2 * rgb0[2] as u16 + rgb1[2] as u16 + 1) / 3) as u8,
            255,
        ];
        palette[3] = [
            ((rgb0[0] as u16 + 2 * rgb1[0] as u16 + 1) / 3) as u8,
            ((rgb0[1] as u16 + 2 * rgb1[1] as u16 + 1) / 3) as u8,
            ((rgb0[2] as u16 + 2 * rgb1[2] as u16 + 1) / 3) as u8,
            255,
        ];
    } else {
        palette[2] = [
            ((rgb0[0] as u16 + rgb1[0] as u16) / 2) as u8,
            ((rgb0[1] as u16 + rgb1[1] as u16) / 2) as u8,
            ((rgb0[2] as u16 + rgb1[2] as u16) / 2) as u8,
            255,
        ];
        palette[3] = [0, 0, 0, 0];
    }

    let indices = u32::from_le_bytes([block[4], block[5], block[6], block[7]]);
    let mut out = [[0u8; 4]; 16];
    for i in 0..16 {
        let idx = ((indices >> (i * 2)) & 0x03) as usize;
        out[i] = palette[idx];
    }
    out
}

pub fn decode_blp2(raw: &[u8]) -> Result<RgbaImage, String> {
    if raw.len() < 1172 || &raw[0..4] != b"BLP2" {
        return Err("Not a valid BLP2 texture".to_string());
    }
    let blp_type = read_u32_le(raw, 4).unwrap_or(0);
    if blp_type != 1 {
        return Err(format!("Unsupported BLP2 type {}", blp_type));
    }
    let encoding = raw[8];
    let alpha_depth = raw[9];
    let alpha_encoding = raw[10];
    let width = read_u32_le(raw, 12).unwrap_or(0);
    let height = read_u32_le(raw, 16).unwrap_or(0);
    if width == 0 || height == 0 || width > 4096 || height > 4096 {
        return Err(format!("Invalid BLP2 dimensions {}x{}", width, height));
    }
    let mip0_off = read_u32_le(raw, 20).unwrap_or(0) as usize;
    let mip0_len = read_u32_le(raw, 20 + 64).unwrap_or(0) as usize;
    if mip0_len == 0 || mip0_off.saturating_add(mip0_len) > raw.len() {
        return Err("BLP2 mipmap 0 out of bounds".to_string());
    }
    let mip = &raw[mip0_off..mip0_off + mip0_len];
    let palette_raw = &raw[148..148 + 1024];

    let mut img = RgbaImage::new(width, height);
    let pixel_count = (width as usize) * (height as usize);

    match encoding {
        // 1 = Uncompressed 256-color BGRA palette + optional planar alpha
        1 => {
            if mip.len() < pixel_count {
                return Err("Truncated paletted BLP2 data".to_string());
            }
            let alpha_plane = &mip[pixel_count..];
            for i in 0..pixel_count {
                let pal_idx = (mip[i] as usize) * 4;
                let b = palette_raw[pal_idx];
                let g = palette_raw[pal_idx + 1];
                let r = palette_raw[pal_idx + 2];
                let a = match alpha_depth {
                    0 => 255,
                    1 => {
                        let byte = alpha_plane.get(i / 8).copied().unwrap_or(0xff);
                        if (byte >> (i % 8)) & 1 != 0 {
                            255
                        } else {
                            0
                        }
                    }
                    4 => {
                        let byte = alpha_plane.get(i / 2).copied().unwrap_or(0xff);
                        let nib = if i % 2 == 0 { byte & 0x0f } else { byte >> 4 };
                        nib * 17
                    }
                    8 => alpha_plane.get(i).copied().unwrap_or(255),
                    _ => 255,
                };
                let dst = i * 4;
                img.data[dst] = r;
                img.data[dst + 1] = g;
                img.data[dst + 2] = b;
                img.data[dst + 3] = a;
            }
        }
        // 2 = DXT1 / DXT3 / DXT5 block compression
        2 => {
            let blocks_x = ((width + 3) / 4) as usize;
            let blocks_y = ((height + 3) / 4) as usize;
            let block_bytes = if alpha_depth > 1 && (alpha_encoding == 1 || alpha_encoding == 7) {
                16usize
            } else {
                8usize
            };
            if mip.len() < blocks_x * blocks_y * block_bytes {
                return Err("Truncated DXT BLP2 data".to_string());
            }
            let mut cursor = 0usize;
            for by in 0..blocks_y {
                for bx in 0..blocks_x {
                    let block = &mip[cursor..cursor + block_bytes];
                    cursor += block_bytes;

                    let pixels = if block_bytes == 8 {
                        decode_dxt_color_block(block, alpha_depth == 1)
                    } else if alpha_encoding == 1 {
                        // DXT3: 8 bytes explicit 4-bit alpha + 8 bytes color
                        let mut px = decode_dxt_color_block(&block[8..16], false);
                        let alpha_bits = u64::from_le_bytes([
                            block[0], block[1], block[2], block[3], block[4], block[5], block[6],
                            block[7],
                        ]);
                        for i in 0..16 {
                            let a4 = ((alpha_bits >> (i * 4)) & 0x0f) as u8;
                            px[i][3] = a4 * 17;
                        }
                        px
                    } else {
                        // DXT5: 2 endpoint bytes + 48-bit (16x3-bit) alpha indices + 8 bytes color
                        let mut px = decode_dxt_color_block(&block[8..16], false);
                        let a0 = block[0];
                        let a1 = block[1];
                        let mut apal = [0u8; 8];
                        apal[0] = a0;
                        apal[1] = a1;
                        if a0 > a1 {
                            for k in 1..=6 {
                                apal[k + 1] = (((7 - k as u16) * a0 as u16
                                    + (k as u16) * a1 as u16
                                    + 3)
                                    / 7) as u8;
                            }
                        } else {
                            for k in 1..=4 {
                                apal[k + 1] = (((5 - k as u16) * a0 as u16
                                    + (k as u16) * a1 as u16
                                    + 2)
                                    / 5) as u8;
                            }
                            apal[6] = 0;
                            apal[7] = 255;
                        }
                        let mut a_idx_bits = 0u64;
                        for k in 0..6 {
                            a_idx_bits |= (block[2 + k] as u64) << (k * 8);
                        }
                        for i in 0..16 {
                            let idx = ((a_idx_bits >> (i * 3)) & 0x07) as usize;
                            px[i][3] = apal[idx];
                        }
                        px
                    };

                    for py in 0..4usize {
                        let y = by * 4 + py;
                        if y >= height as usize {
                            continue;
                        }
                        for px_x in 0..4usize {
                            let x = bx * 4 + px_x;
                            if x >= width as usize {
                                continue;
                            }
                            let dst = (y * (width as usize) + x) * 4;
                            let rgba = pixels[py * 4 + px_x];
                            img.data[dst..dst + 4].copy_from_slice(&rgba);
                        }
                    }
                }
            }
        }
        // 3 = Uncompressed BGRA8888
        3 => {
            if mip.len() < pixel_count * 4 {
                return Err("Truncated raw BGRA BLP2 data".to_string());
            }
            for i in 0..pixel_count {
                let s = i * 4;
                img.data[s] = mip[s + 2];
                img.data[s + 1] = mip[s + 1];
                img.data[s + 2] = mip[s];
                img.data[s + 3] = mip[s + 3];
            }
        }
        other => {
            return Err(format!("Unsupported BLP2 encoding {}", other));
        }
    }

    Ok(img)
}

fn crc32_png(chunk_type: &[u8; 4], data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in chunk_type.iter().chain(data.iter()) {
        crc ^= b as u32;
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xedb8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

fn write_png_chunk(out: &mut Vec<u8>, chunk_type: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(chunk_type);
    out.extend_from_slice(data);
    out.extend_from_slice(&crc32_png(chunk_type, data).to_be_bytes());
}

pub fn encode_png_rgba(img: &RgbaImage) -> Result<Vec<u8>, String> {
    let row_bytes = (img.width as usize) * 4;
    let mut raw_scanlines = Vec::with_capacity((row_bytes + 1) * (img.height as usize));
    for y in 0..(img.height as usize) {
        raw_scanlines.push(0u8); // Filter type 0 (None)
        let start = y * row_bytes;
        raw_scanlines.extend_from_slice(&img.data[start..start + row_bytes]);
    }

    let mut enc = ZlibEncoder::new(Vec::new(), Compression::fast());
    enc.write_all(&raw_scanlines)
        .map_err(|e| format!("PNG zlib encode failed: {}", e))?;
    let idat = enc
        .finish()
        .map_err(|e| format!("PNG zlib finish failed: {}", e))?;

    let mut out = Vec::with_capacity(64 + idat.len());
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");

    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&img.width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&img.height.to_be_bytes());
    ihdr[8] = 8; // 8-bit depth
    ihdr[9] = 6; // RGBA color type
    ihdr[10] = 0;
    ihdr[11] = 0;
    ihdr[12] = 0;
    write_png_chunk(&mut out, b"IHDR", &ihdr);
    write_png_chunk(&mut out, b"IDAT", &idat);
    write_png_chunk(&mut out, b"IEND", &[]);
    Ok(out)
}

// ============================================================================
// Zone Map Registry (Crowdsourced `codex_zone_maps` + Official DB2 Fallback)
// ============================================================================

#[derive(Debug, Clone)]
pub struct ZoneMapSpec {
    pub ui_map_id: u32,
    pub floor_index: u32,
    pub label: String,
    pub layer_width: u32,
    pub layer_height: u32,
    pub tile_width: u32,
    pub tile_height: u32,
    pub tiles: Vec<(u32, u32, u32)>, // (row, col, file_data_id)
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ZoneMapFloorInfo {
    pub floor: u32,
    pub ui_map_id: u32,
    pub label: String,
    pub width: u32,
    pub height: u32,
}

static DB2_ZONE_INDEX: OnceLock<RwLock<HashMap<String, Vec<ZoneMapSpec>>>> = OnceLock::new();
static DB2_UIMAP_INDEX: OnceLock<RwLock<HashMap<u32, Vec<ZoneMapSpec>>>> = OnceLock::new();

fn zone_index_lock() -> &'static RwLock<HashMap<String, Vec<ZoneMapSpec>>> {
    DB2_ZONE_INDEX.get_or_init(|| RwLock::new(HashMap::new()))
}

fn uimap_index_lock() -> &'static RwLock<HashMap<u32, Vec<ZoneMapSpec>>> {
    DB2_UIMAP_INDEX.get_or_init(|| RwLock::new(HashMap::new()))
}

pub fn normalize_zone_key(raw: &str) -> String {
    raw.trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

fn parse_csv_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' {
            if in_quotes && chars.peek() == Some(&'"') {
                cur.push('"');
                let _ = chars.next();
            } else {
                in_quotes = !in_quotes;
            }
        } else if c == ',' && !in_quotes {
            fields.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
    }
    fields.push(cur);
    fields
}

async fn ensure_db2_zone_index_loaded(http: &reqwest::Client, cache_dir: &Path) {
    {
        let guard = zone_index_lock().read().await;
        if !guard.is_empty() {
            return;
        }
    }

    let mut write_guard = zone_index_lock().write().await;
    if !write_guard.is_empty() {
        return;
    }
    let mut uimap_guard = uimap_index_lock().write().await;

    let db2_dir = cache_dir.join("db2");
    let _ = fs::create_dir_all(&db2_dir);

    // Track (zone_key, ui_map_id, layer_index) to avoid duplicate floor entries across products
    let mut seen_floors: std::collections::HashSet<(String, u32, u32)> =
        std::collections::HashSet::new();

    // Load both Classic Era (overworld zones) and Retail (multi-floor dungeon & raid maps missing from Classic Era DB2!)
    for product in ["wow_classic_era", "wow"] {
        let uimap_csv = fetch_or_cache_text(
            http,
            &db2_dir.join(format!("UiMap_{}.csv", product)),
            &format!("https://wago.tools/db2/UiMap/csv?product={}", product),
        )
        .await;
        let xart_csv = fetch_or_cache_text(
            http,
            &db2_dir.join(format!("UiMapXMapArt_{}.csv", product)),
            &format!("https://wago.tools/db2/UiMapXMapArt/csv?product={}", product),
        )
        .await;
        let tile_csv = fetch_or_cache_text(
            http,
            &db2_dir.join(format!("UiMapArtTile_{}.csv", product)),
            &format!("https://wago.tools/db2/UiMapArtTile/csv?product={}", product),
        )
        .await;

        let (Some(uimap_txt), Some(xart_txt), Some(tile_txt)) = (uimap_csv, xart_csv, tile_csv)
        else {
            continue;
        };

        // 1. Parse UiMap: Name_lang,ID,...,Type
        // Prefer Type == 3 (Zone) and Type == 4 (Dungeon)
        let mut map_names: Vec<(String, u32, u32)> = Vec::new();
        for (idx, line) in uimap_txt.lines().enumerate() {
            if idx == 0 || line.trim().is_empty() {
                continue;
            }
            let cols = parse_csv_line(line);
            if cols.len() >= 6 {
                let name = cols[0].trim();
                let id = cols[1].trim().parse::<u32>().unwrap_or(0);
                let mtype = cols[5].trim().parse::<u32>().unwrap_or(0);
                if id > 0 && !name.is_empty() {
                    map_names.push((name.to_string(), id, mtype));
                }
            }
        }
        map_names.sort_by_key(|(_, id, mtype)| {
            let prio = match *mtype {
                3 => 0,
                4 => 1,
                _ => 2,
            };
            (prio, *id)
        });

        // 2. Parse UiMapXMapArt: ID,PhaseID,UiMapArtID,UiMapID
        let mut uimap_to_art: HashMap<u32, u32> = HashMap::new();
        for (idx, line) in xart_txt.lines().enumerate() {
            if idx == 0 || line.trim().is_empty() {
                continue;
            }
            let cols = parse_csv_line(line);
            if cols.len() >= 4 {
                let phase = cols[1].trim().parse::<u32>().unwrap_or(0);
                let art_id = cols[2].trim().parse::<u32>().unwrap_or(0);
                let map_id = cols[3].trim().parse::<u32>().unwrap_or(0);
                if art_id > 0 && map_id > 0 && (phase == 0 || !uimap_to_art.contains_key(&map_id)) {
                    uimap_to_art.insert(map_id, art_id);
                }
            }
        }

        // 3. Parse UiMapArtTile: ID,RowIndex,ColIndex,LayerIndex,FileDataID,UiMapArtID
        // Keep ALL layers (not just layer 0) so multi-floor dungeons preserve every floor!
        let mut art_tiles: HashMap<u32, std::collections::BTreeMap<u32, Vec<(u32, u32, u32)>>> =
            HashMap::new();
        for (idx, line) in tile_txt.lines().enumerate() {
            if idx == 0 || line.trim().is_empty() {
                continue;
            }
            let cols = parse_csv_line(line);
            if cols.len() >= 6 {
                let row = cols[1].trim().parse::<u32>().unwrap_or(0);
                let col = cols[2].trim().parse::<u32>().unwrap_or(0);
                let layer = cols[3].trim().parse::<u32>().unwrap_or(0);
                let fdid = cols[4].trim().parse::<u32>().unwrap_or(0);
                let art_id = cols[5].trim().parse::<u32>().unwrap_or(0);
                if fdid > 0 && art_id > 0 {
                    art_tiles
                        .entry(art_id)
                        .or_default()
                        .entry(layer)
                        .or_default()
                        .push((row, col, fdid));
                }
            }
        }

        for (name, map_id, mtype) in map_names {
            let key = normalize_zone_key(&name);
            if key.is_empty() {
                continue;
            }
            let Some(&art_id) = uimap_to_art.get(&map_id) else {
                continue;
            };
            let Some(layers_map) = art_tiles.get(&art_id) else {
                continue;
            };
            // Skip adding duplicate overworld zones from Retail if Classic Era already populated it
            if product == "wow" && mtype == 3 && write_guard.contains_key(&key) {
                continue;
            }
            for (&layer_idx, tiles) in layers_map {
                if tiles.is_empty() {
                    continue;
                }
                if !seen_floors.insert((key.clone(), map_id, layer_idx)) {
                    continue;
                }
                let max_col = tiles.iter().map(|t| t.1).max().unwrap_or(0) + 1;
                let max_row = tiles.iter().map(|t| t.0).max().unwrap_or(0) + 1;
                let (lw, lh, tw, th) = if max_col == 4 && max_row == 3 {
                    (1002, 668, 256, 256)
                } else {
                    (max_col * 256, max_row * 256, 256, 256)
                };
                let entry_list = write_guard.entry(key.clone()).or_default();
                let next_floor = entry_list.len() as u32;
                let label = if next_floor == 0 && layers_map.len() == 1 {
                    name.clone()
                } else {
                    format!("Floor {}", next_floor + 1)
                };
                let spec = ZoneMapSpec {
                    ui_map_id: map_id,
                    floor_index: next_floor,
                    label,
                    layer_width: lw,
                    layer_height: lh,
                    tile_width: tw,
                    tile_height: th,
                    tiles: tiles.clone(),
                };
                uimap_guard.entry(map_id).or_default().push(spec.clone());
                entry_list.push(spec);
            }
        }
    }
}

async fn fetch_or_cache_text(
    http: &reqwest::Client,
    cache_path: &Path,
    url: &str,
) -> Option<String> {
    if let Ok(existing) = fs::read_to_string(cache_path) {
        if existing.len() > 64 {
            return Some(existing);
        }
    }
    let resp = http
        .get(url)
        .header("User-Agent", "LiteForge-Codex-Media/1.0")
        .timeout(std::time::Duration::from_secs(20))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let txt = resp.text().await.ok()?;
    if txt.len() > 64 {
        let _ = fs::write(cache_path, &txt);
        return Some(txt);
    }
    None
}

async fn fetch_casc_blp_decoded(
    http: &reqwest::Client,
    blp_cache_dir: &Path,
    fdid: u32,
) -> Result<RgbaImage, String> {
    let raw_cache = blp_cache_dir.join(format!("{}.blp", fdid));
    if let Ok(bytes) = fs::read(&raw_cache) {
        if let Ok(img) = decode_blp2(&bytes) {
            return Ok(img);
        }
    }
    let url = format!("https://wago.tools/api/casc/{}", fdid);
    let resp = http
        .get(&url)
        .header("User-Agent", "LiteForge-Codex-Media/1.0")
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| format!("CASC fetch error for {}: {}", fdid, e))?;
    if !resp.status().is_success() {
        return Err(format!("CASC HTTP {} for {}", resp.status(), fdid));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("CASC body error for {}: {}", fdid, e))?;
    let img = decode_blp2(&bytes)?;
    let _ = fs::create_dir_all(blp_cache_dir);
    let _ = fs::write(&raw_cache, &bytes);
    Ok(img)
}

fn media_cache_root(state: &AppState) -> std::path::PathBuf {
    state
        .codex_batches_dir
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("media_cache")
}

fn image_response(content_type: &'static str, bytes: Vec<u8>) -> Response {
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, content_type),
            (
                header::CACHE_CONTROL,
                "public, max-age=604800, stale-while-revalidate=2592000",
            ),
        ],
        bytes,
    )
        .into_response()
}

fn png_response(bytes: Vec<u8>) -> Response {
    image_response("image/png", bytes)
}

fn jpg_response(bytes: Vec<u8>) -> Response {
    image_response("image/jpeg", bytes)
}

// ============================================================================
// HTTP Handlers: `/api/v1/db/icon/{spec}` & `/api/v1/db/zone-map`
// ============================================================================

pub async fn get_codex_icon(
    State(state): State<Arc<AppState>>,
    AxumPath(spec): AxumPath<String>,
) -> Response {
    let trimmed = spec
        .trim()
        .trim_end_matches(".png")
        .trim_end_matches(".jpg")
        .trim();
    if trimmed.is_empty() || trimmed.len() > 96 {
        return StatusCode::BAD_REQUEST.into_response();
    }

    let root = media_cache_root(&state);
    let icons_dir = root.join("icons");
    let blp_dir = root.join("blp");

    // Case 1: Numeric FileDataID (captured directly by GetItemInfo / GetItemInfoInstant / GetSpellInfo in-game!)
    if let Ok(fdid) = trimmed.parse::<u32>() {
        if fdid == 0 {
            return StatusCode::NOT_FOUND.into_response();
        }
        let png_path = icons_dir.join(format!("{}.png", fdid));
        if let Ok(cached) = fs::read(&png_path) {
            return png_response(cached);
        }
        let s3_key = format!("media/icons/{}.png", fdid);
        if let Some(remote) = crate::object_store::get_object(&state.http, &s3_key).await {
            let _ = fs::create_dir_all(&icons_dir);
            let _ = fs::write(&png_path, &remote);
            return png_response(remote);
        }
        match fetch_casc_blp_decoded(&state.http, &blp_dir, fdid).await {
            Ok(img) => match encode_png_rgba(&img) {
                Ok(png) => {
                    let _ = fs::create_dir_all(&icons_dir);
                    let _ = fs::write(&png_path, &png);
                    crate::object_store::spawn_put_object(
                        state.http.clone(),
                        s3_key,
                        "image/png",
                        png.clone(),
                    );
                    return png_response(png);
                }
                Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
            },
            Err(_) => return StatusCode::NOT_FOUND.into_response(),
        }
    }

    // Case 2: Safe alphanumeric icon slug (e.g. "inv_sword_04") -> cache locally on disk
    // so subsequent requests never pay a 308 redirect + external CDN hop.
    let slug: String = trimmed
        .to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    if slug.is_empty() {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let jpg_path = icons_dir.join(format!("{}.jpg", slug));
    if let Ok(cached) = fs::read(&jpg_path) {
        return jpg_response(cached);
    }
    let s3_key = format!("media/icons/{}.jpg", slug);
    if let Some(remote) = crate::object_store::get_object(&state.http, &s3_key).await {
        let _ = fs::create_dir_all(&icons_dir);
        let tmp_path = icons_dir.join(format!("{}.jpg.tmp", slug));
        if fs::write(&tmp_path, &remote).is_ok() {
            let _ = fs::rename(&tmp_path, &jpg_path);
        }
        return jpg_response(remote);
    }
    let upstream = format!(
        "https://render.worldofwarcraft.com/us/icons/56/{}.jpg",
        slug
    );
    if let Ok(resp) = state
        .http
        .get(&upstream)
        .timeout(std::time::Duration::from_secs(6))
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(bytes) = resp.bytes().await {
                if !bytes.is_empty() && bytes.len() <= 256 * 1024 {
                    let _ = fs::create_dir_all(&icons_dir);
                    let tmp_path = icons_dir.join(format!("{}.jpg.tmp", slug));
                    if fs::write(&tmp_path, &bytes).is_ok() {
                        let _ = fs::rename(&tmp_path, &jpg_path);
                    }
                    let owned = bytes.to_vec();
                    crate::object_store::spawn_put_object(
                        state.http.clone(),
                        s3_key,
                        "image/jpeg",
                        owned.clone(),
                    );
                    return jpg_response(owned);
                }
            }
        }
    }
    Redirect::permanent(&upstream).into_response()
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ZoneMapQuery {
    #[serde(default)]
    pub zone: String,
    #[serde(default)]
    pub flavor: String,
    #[serde(default)]
    pub floor: Option<u32>,
    #[serde(default, alias = "ui_map_id")]
    pub ui_map_id: Option<u32>,
}

pub async fn get_codex_zone_map_floors(
    State(state): State<Arc<AppState>>,
    Query(q): Query<ZoneMapQuery>,
) -> Response {
    let zone_key = normalize_zone_key(&q.zone);
    if zone_key.is_empty() && q.ui_map_id.unwrap_or(0) == 0 {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let root = media_cache_root(&state);
    ensure_db2_zone_index_loaded(&state.http, &root).await;

    let floors: Vec<ZoneMapFloorInfo> = if let Some(mid) = q.ui_map_id.filter(|&id| id > 0) {
        let uguard = uimap_index_lock().read().await;
        uguard
            .get(&mid)
            .map(|list| {
                list.iter()
                    .enumerate()
                    .map(|(i, s)| ZoneMapFloorInfo {
                        floor: i as u32,
                        ui_map_id: s.ui_map_id,
                        label: if list.len() > 1 {
                            format!("Floor {}", i + 1)
                        } else {
                            s.label.clone()
                        },
                        width: s.layer_width,
                        height: s.layer_height,
                    })
                    .collect()
            })
            .unwrap_or_default()
    } else {
        let zguard = zone_index_lock().read().await;
        zguard
            .get(&zone_key)
            .map(|list| {
                list.iter()
                    .enumerate()
                    .map(|(i, s)| ZoneMapFloorInfo {
                        floor: i as u32,
                        ui_map_id: s.ui_map_id,
                        label: if list.len() > 1 {
                            format!("Floor {}", i + 1)
                        } else {
                            s.label.clone()
                        },
                        width: s.layer_width,
                        height: s.layer_height,
                    })
                    .collect()
            })
            .unwrap_or_default()
    };

    axum::Json(serde_json::json!({
        "zone": q.zone,
        "floors": floors,
    }))
    .into_response()
}

/// Backend-driven boss, rare, and elite pins for dungeon & zone maps from crowdsourced Codex data.
pub async fn get_codex_zone_map_pins(
    State(_state): State<Arc<AppState>>,
    Query(q): Query<ZoneMapQuery>,
) -> Response {
    let zone_trim = q.zone.trim();
    if zone_trim.is_empty() {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let flavor = if q.flavor.trim().is_empty() {
        "forever"
    } else {
        q.flavor.trim()
    };
    let mut pins: Vec<serde_json::Value> = Vec::new();
    if let Some(client) = crate::pg::get_client().await {
        if let Ok(rows) = client
            .query(
                "SELECT e.entry_id,
                        e.name,
                        COALESCE(e.data->>'sub_name', ''),
                        CASE
                            WHEN COALESCE(e.data->>'rank', '') ~ '^[0-9]+$' THEN (e.data->>'rank')::bigint
                            WHEN LOWER(COALESCE(e.data->>'classification', '')) IN ('worldboss', 'boss') THEN 3
                            WHEN LOWER(COALESCE(e.data->>'classification', '')) = 'rareelite' THEN 2
                            WHEN LOWER(COALESCE(e.data->>'classification', '')) = 'rare' THEN 4
                            WHEN LOWER(COALESCE(e.data->>'classification', '')) = 'elite' THEN 1
                            ELSE 0
                        END AS rank,
                        CASE WHEN COALESCE(e.data->>'min_level', '') ~ '^[0-9]+$' THEN (e.data->>'min_level')::bigint ELSE 0 END AS min_level,
                        CASE WHEN COALESCE(e.data->>'max_level', '') ~ '^[0-9]+$' THEN (e.data->>'max_level')::bigint ELSE 0 END AS max_level,
                        COALESCE(
                            NULLIF(CASE WHEN COALESCE(e.data->>'x', '') ~ '^[0-9]+(\\.[0-9]+)?$' THEN (e.data->>'x')::double precision ELSE 0 END, 0),
                            s.x_avg,
                            0
                        ) AS x,
                        COALESCE(
                            NULLIF(CASE WHEN COALESCE(e.data->>'y', '') ~ '^[0-9]+(\\.[0-9]+)?$' THEN (e.data->>'y')::double precision ELSE 0 END, 0),
                            s.y_avg,
                            0
                        ) AS y,
                        CASE WHEN COALESCE(e.data->>'kill_samples', '') ~ '^[0-9]+$' THEN (e.data->>'kill_samples')::bigint ELSE COALESCE(s.samples, 0) END AS kill_samples
                 FROM codex_entries e
                 LEFT JOIN LATERAL (
                     SELECT sp.x_avg, sp.y_avg, sp.samples
                     FROM codex_spawns sp
                     WHERE sp.flavor = e.flavor
                       AND sp.entity_type = 'npc'
                       AND sp.entity_id = e.entry_id
                       AND LOWER(sp.zone_name) = LOWER($2)
                     ORDER BY sp.samples DESC
                     LIMIT 1
                 ) s ON TRUE
                 WHERE (e.flavor = $1 OR e.flavor = 'forever')
                   AND e.entry_type = 'npc'
                   AND LOWER(e.zone_name) = LOWER($2)
                   AND COALESCE(
                       NULLIF(CASE WHEN COALESCE(e.data->>'x', '') ~ '^[0-9]+(\\.[0-9]+)?$' THEN (e.data->>'x')::double precision ELSE 0 END, 0),
                       s.x_avg,
                       0
                   ) > 0
                   AND COALESCE(
                       NULLIF(CASE WHEN COALESCE(e.data->>'y', '') ~ '^[0-9]+(\\.[0-9]+)?$' THEN (e.data->>'y')::double precision ELSE 0 END, 0),
                       s.y_avg,
                       0
                   ) > 0
                 ORDER BY rank DESC, kill_samples DESC
                 LIMIT 120",
                &[&flavor, &zone_trim],
            )
            .await
        {
            for r in rows {
                let rank: i64 = r.get(3);
                let kind = if rank >= 3 {
                    "boss"
                } else if rank == 2 || rank == 4 {
                    "rare"
                } else if rank == 1 {
                    "elite"
                } else {
                    "npc"
                };
                pins.push(serde_json::json!({
                    "npcId": r.get::<_, i64>(0),
                    "name": r.get::<_, String>(1),
                    "subName": r.get::<_, String>(2),
                    "rank": rank,
                    "kind": kind,
                    "minLevel": r.get::<_, i64>(4),
                    "maxLevel": r.get::<_, i64>(5),
                    "x": r.get::<_, f64>(6),
                    "y": r.get::<_, f64>(7),
                    "killSamples": r.get::<_, i64>(8),
                }));
            }
        }
    }
    axum::Json(serde_json::json!({
        "zone": zone_trim,
        "flavor": flavor,
        "pins": pins,
    }))
    .into_response()
}

pub async fn get_codex_zone_map(
    State(state): State<Arc<AppState>>,
    Query(q): Query<ZoneMapQuery>,
) -> Response {
    let zone_key = normalize_zone_key(&q.zone);
    let requested_mid = q.ui_map_id.unwrap_or(0);
    let requested_floor = q.floor.unwrap_or(0) as usize;
    if zone_key.is_empty() && requested_mid == 0 {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let flavor = crate::sanitize_part(
        if q.flavor.trim().is_empty() {
            "forever"
        } else {
            &q.flavor
        },
        24,
    );

    let root = media_cache_root(&state);
    let maps_dir = root.join("maps");
    let blp_dir = root.join("blp");

    // 1. First check if a crowdsourced zone map exists in `codex_zone_maps` (supports custom WoW Forever zones!)
    let crowdsourced_spec: Option<ZoneMapSpec> = if let Some(client) = crate::pg::get_client().await
    {
        client
            .query_opt(
                "SELECT ui_map_id, layer_width, layer_height, tile_width, tile_height, tiles::TEXT
                 FROM codex_zone_maps
                 WHERE (flavor = $1 OR flavor = 'forever') AND zone_key = $2
                 ORDER BY CASE WHEN flavor = $1 THEN 0 ELSE 1 END
                 LIMIT 1",
                &[&flavor, &zone_key],
            )
            .await
            .ok()
            .flatten()
            .and_then(|r| {
                let ui_map_id: i32 = r.get(0);
                let lw: i32 = r.get(1);
                let lh: i32 = r.get(2);
                let tw: i32 = r.get(3);
                let th: i32 = r.get(4);
                let tjson: String = r.get(5);
                let flat_ids: Vec<u32> = serde_json::from_str(&tjson).ok()?;
                if flat_ids.is_empty() {
                    return None;
                }
                let tw_u = (tw.max(64) as u32).min(1024);
                let lw_u = (lw.max(256) as u32).min(4096);
                let lh_u = (lh.max(256) as u32).min(4096);
                let th_u = (th.max(64) as u32).min(1024);
                let cols = ((lw_u + tw_u - 1) / tw_u).max(1);
                let tiles: Vec<(u32, u32, u32)> = flat_ids
                    .into_iter()
                    .enumerate()
                    .filter(|(_, fdid)| *fdid > 0)
                    .map(|(i, fdid)| ((i as u32) / cols, (i as u32) % cols, fdid))
                    .collect();
                Some(ZoneMapSpec {
                    ui_map_id: ui_map_id.max(0) as u32,
                    floor_index: 0,
                    label: q.zone.clone(),
                    layer_width: lw_u,
                    layer_height: lh_u,
                    tile_width: tw_u,
                    tile_height: th_u,
                    tiles,
                })
            })
    } else {
        None
    };

    let spec = if requested_floor == 0 && requested_mid == 0 && crowdsourced_spec.is_some() {
        crowdsourced_spec.unwrap()
    } else {
        ensure_db2_zone_index_loaded(&state.http, &root).await;
        let found = if requested_mid > 0 {
            let uguard = uimap_index_lock().read().await;
            uguard
                .get(&requested_mid)
                .and_then(|list| list.get(requested_floor).or_else(|| list.first()))
                .cloned()
        } else {
            None
        };
        let found = match found {
            Some(s) => Some(s),
            None => {
                let zguard = zone_index_lock().read().await;
                zguard
                    .get(&zone_key)
                    .and_then(|list| list.get(requested_floor).or_else(|| list.first()))
                    .cloned()
            }
        };
        match found.or(crowdsourced_spec) {
            Some(s) => s,
            None => return StatusCode::NOT_FOUND.into_response(),
        }
    };

    let cache_key = if spec.ui_map_id > 0 {
        format!("uimap_{}_f{}_{}.png", spec.ui_map_id, spec.floor_index, zone_key)
    } else {
        format!("zone_{}_f{}.png", zone_key, spec.floor_index)
    };
    let png_path = maps_dir.join(&cache_key);
    if let Ok(cached) = fs::read(&png_path) {
        return png_response(cached);
    }

    // Fetch & decode all tiles concurrently, then stitch into `layer_width x layer_height`
    let mut canvas = RgbaImage::new(spec.layer_width, spec.layer_height);
    let mut handles = Vec::with_capacity(spec.tiles.len());
    for (row, col, fdid) in spec.tiles {
        let http = state.http.clone();
        let bdir = blp_dir.clone();
        handles.push(tokio::spawn(async move {
            let img = fetch_casc_blp_decoded(&http, &bdir, fdid).await?;
            Ok::<(u32, u32, RgbaImage), String>((row, col, img))
        }));
    }

    let mut blitted_any = false;
    for h in handles {
        if let Ok(Ok((row, col, tile_img))) = h.await {
            canvas.blit(&tile_img, col * spec.tile_width, row * spec.tile_height);
            blitted_any = true;
        }
    }
    if !blitted_any {
        return StatusCode::NOT_FOUND.into_response();
    }

    match encode_png_rgba(&canvas) {
        Ok(png) => {
            let _ = fs::create_dir_all(&maps_dir);
            let _ = fs::write(&png_path, &png);
            png_response(png)
        }
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blp2_dxt1_decodes_and_encodes_valid_png() {
        // Construct a minimal synthetic 4x4 BLP2 DXT1 texture (red solid 4x4 block)
        let mut blp = vec![0u8; 1172 + 8];
        blp[0..4].copy_from_slice(b"BLP2");
        blp[4..8].copy_from_slice(&1u32.to_le_bytes()); // type = 1
        blp[8] = 2; // encoding = 2 (DXT)
        blp[9] = 0; // alpha_depth = 0
        blp[10] = 0; // alpha_encoding = 0 (DXT1)
        blp[11] = 0;
        blp[12..16].copy_from_slice(&4u32.to_le_bytes()); // width = 4
        blp[16..20].copy_from_slice(&4u32.to_le_bytes()); // height = 4
        blp[20..24].copy_from_slice(&1172u32.to_le_bytes()); // mip0 offset
        blp[20 + 64..24 + 64].copy_from_slice(&8u32.to_le_bytes()); // mip0 size = 8 bytes
        // RGB565 pure red = 0xF800
        blp[1172..1174].copy_from_slice(&0xF800u16.to_le_bytes());
        blp[1174..1176].copy_from_slice(&0xF800u16.to_le_bytes());
        blp[1176..1180].copy_from_slice(&0u32.to_le_bytes());

        let img = decode_blp2(&blp).expect("BLP2 DXT1 should decode");
        assert_eq!(img.width, 4);
        assert_eq!(img.height, 4);
        assert_eq!(&img.data[0..4], &[255, 0, 0, 255]);

        let png = encode_png_rgba(&img).expect("PNG should encode");
        assert_eq!(&png[0..8], b"\x89PNG\r\n\x1a\n");
    }
}
