//! Keeps previews small: turntable frames packed into one JPEG strip, 3D copies with shrunk
//! textures, and a size limit on the cache of 3D copies.

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, GenericImage, ImageFormat, RgbImage};
use std::fs;
use std::io::{self, Cursor};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const TURNTABLE_FILE: &str = "turntable.jpg";
const JPEG_QUALITY: u8 = 82;
/// Largest texture side kept in a 3D preview copy.
const MAX_TEXTURE_PX: u32 = 512;

/// Packs `turn_00.png`, `turn_01.png`… in a model folder into one horizontal `turntable.jpg`
/// strip and deletes the frames. Does nothing if there are no frames.
pub fn pack_turntable(model_dir: &Path) -> io::Result<()> {
    let mut frames: Vec<PathBuf> = fs::read_dir(model_dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            name.starts_with("turn_") && name.ends_with(".png")
        })
        .collect();
    if frames.is_empty() {
        return Ok(());
    }
    frames.sort();

    let images: Vec<DynamicImage> =
        frames.iter().map(|f| image::open(f).map_err(io::Error::other)).collect::<io::Result<_>>()?;
    let (w, h) = (images[0].width(), images[0].height());
    let mut strip = RgbImage::new(w * images.len() as u32, h);
    for (i, frame) in images.iter().enumerate() {
        strip.copy_from(&frame.to_rgb8(), i as u32 * w, 0).map_err(io::Error::other)?;
    }
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY).encode_image(&strip).map_err(io::Error::other)?;
    fs::write(model_dir.join(TURNTABLE_FILE), out)?;
    for f in frames {
        fs::remove_file(f)?;
    }
    Ok(())
}

/// Four turntable frames a quarter turn apart, as one 2x2 JPEG: a compact way to show a model
/// from all sides (used by the MCP server so Claude can look at models).
pub fn turntable_quad(strip: &Path, frames: u32) -> io::Result<Vec<u8>> {
    let img = image::open(strip).map_err(io::Error::other)?.to_rgb8();
    let w = img.width() / frames;
    let h = img.height();
    let mut quad = RgbImage::new(w * 2, h * 2);
    for (slot, frame) in [0, frames / 4, frames / 2, frames * 3 / 4].into_iter().enumerate() {
        let tile = image::imageops::crop_imm(&img, frame * w, 0, w, h).to_image();
        quad.copy_from(&tile, (slot as u32 % 2) * w, (slot as u32 / 2) * h).map_err(io::Error::other)?;
    }
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY).encode_image(&quad).map_err(io::Error::other)?;
    Ok(out)
}

/// Rewrites a `.glb` so no texture is larger than 512 px, storing opaque ones as JPEG.
/// Unreal's exporter copies simple textures at their source size, often 4K.
pub fn shrink_glb(path: &Path) -> io::Result<()> {
    let data = fs::read(path)?;
    let bad = || io::Error::other("Not a binary glTF file");
    if data.len() < 20 || &data[0..4] != b"glTF" {
        return Err(bad());
    }
    let u32_at = |i: usize| u32::from_le_bytes(data[i..i + 4].try_into().unwrap()) as usize;
    let json_len = u32_at(12);
    let mut json: serde_json::Value = serde_json::from_slice(&data[20..20 + json_len]).map_err(io::Error::other)?;
    let bin_start = 20 + json_len;
    if data.len() < bin_start + 8 {
        return Ok(()); // no binary chunk, nothing to shrink
    }
    let bin_len = u32_at(bin_start);
    let bin = &data[bin_start + 8..bin_start + 8 + bin_len];

    let views = json["bufferViews"].as_array().cloned().unwrap_or_default();
    if views.iter().any(|v| v["buffer"].as_u64().unwrap_or(0) != 0) {
        return Ok(());
    }
    let view_bytes = |v: &serde_json::Value| {
        let start = v["byteOffset"].as_u64().unwrap_or(0) as usize;
        &bin[start..start + v["byteLength"].as_u64().unwrap_or(0) as usize]
    };

    // New bytes for buffer views that hold images we shrank.
    let mut replaced: Vec<Option<Vec<u8>>> = vec![None; views.len()];
    if let Some(images) = json["images"].as_array_mut() {
        for img in images {
            let Some(view) = img["bufferView"].as_u64().map(|v| v as usize) else { continue };
            let Some(original) = views.get(view).map(view_bytes) else { continue };
            if let Some((bytes, mime)) = shrink_image(original) {
                img["mimeType"] = mime.into();
                replaced[view] = Some(bytes);
            }
        }
    }
    if replaced.iter().all(Option::is_none) {
        return Ok(());
    }

    let mut new_bin = Vec::with_capacity(bin.len());
    let mut new_views = views.clone();
    for (i, view) in new_views.iter_mut().enumerate() {
        while new_bin.len() % 4 != 0 {
            new_bin.push(0);
        }
        let bytes = replaced[i].as_deref().unwrap_or_else(|| view_bytes(&views[i]));
        view["byteOffset"] = new_bin.len().into();
        view["byteLength"] = bytes.len().into();
        new_bin.extend_from_slice(bytes);
    }
    while new_bin.len() % 4 != 0 {
        new_bin.push(0);
    }
    json["bufferViews"] = new_views.into();
    json["buffers"][0]["byteLength"] = new_bin.len().into();

    let mut json_bytes = serde_json::to_vec(&json).map_err(io::Error::other)?;
    while json_bytes.len() % 4 != 0 {
        json_bytes.push(b' ');
    }
    let total = 12 + 8 + json_bytes.len() + 8 + new_bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(new_bin.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&new_bin);
    fs::write(path, out)
}

/// A smaller encoding of one texture, or `None` if it is already small enough.
fn shrink_image(bytes: &[u8]) -> Option<(Vec<u8>, &'static str)> {
    let img = image::load_from_memory(bytes).ok()?;
    let img = if img.width().max(img.height()) > MAX_TEXTURE_PX {
        img.resize(MAX_TEXTURE_PX, MAX_TEXTURE_PX, FilterType::Triangle)
    } else {
        img
    };
    let transparent = img.color().has_alpha() && img.to_rgba8().pixels().any(|p| p[3] < 255);
    let mut out = Vec::new();
    let mime = if transparent {
        img.write_to(&mut Cursor::new(&mut out), ImageFormat::Png).ok()?;
        "image/png"
    } else {
        JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY).encode_image(&img.to_rgb8()).ok()?;
        "image/jpeg"
    };
    (out.len() < bytes.len()).then_some((out, mime))
}

/// Marks a 3D copy as just used, so the cache limit removes it last.
pub fn touch(path: &Path) {
    if let Ok(file) = fs::File::options().write(true).open(path) {
        let _ = file.set_modified(SystemTime::now());
    }
}

/// Deletes the least recently used 3D copies until all of them fit in `limit_bytes`.
/// `keep` is never deleted. A limit of 0 means no limit.
pub fn enforce_cache_limit(library_dir: &Path, limit_bytes: u64, keep: Option<&Path>) {
    if limit_bytes == 0 {
        return;
    }
    let mut copies: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
    let Ok(packs) = fs::read_dir(library_dir.join("packs")) else { return };
    for pack in packs.filter_map(|e| e.ok()) {
        let Ok(models) = fs::read_dir(pack.path().join("models")) else { continue };
        for model in models.filter_map(|e| e.ok()) {
            let Ok(files) = fs::read_dir(model.path()) else { continue };
            for f in files.filter_map(|e| e.ok()) {
                let path = f.path();
                if path.extension().is_some_and(|e| e == "glb") {
                    if let Ok(meta) = f.metadata() {
                        copies.push((meta.modified().unwrap_or(SystemTime::UNIX_EPOCH), meta.len(), path));
                    }
                }
            }
        }
    }
    let mut total: u64 = copies.iter().map(|c| c.1).sum();
    copies.sort_by_key(|c| c.0); // oldest first
    for (_, size, path) in copies {
        if total <= limit_bytes {
            break;
        }
        if keep.is_some_and(|k| k == path) {
            continue;
        }
        if fs::remove_file(&path).is_ok() {
            total -= size;
        }
    }
}
