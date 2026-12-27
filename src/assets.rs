use crate::{check, field, invalid, now, one, Access, Error, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use image::{codecs::jpeg::JpegEncoder, ImageFormat, ImageReader, Limits};
use rusqlite::{params, Connection};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Cursor, Read},
    path::Path,
};

pub const MAX_BYTES: usize = 24 * 1024 * 1024;
const MAX_TEXT: usize = 64 * 1024;
/// Use exactly one field. A path is relative to the configured import root.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Artifact {
    /// UTF-8 copy, Markdown or code. Always rendered as plain text.
    pub text: Option<String>,
    /// An existing asset in this library.
    pub asset_id: Option<String>,
    /// A file below --import-root. Never fetched from a URL.
    pub path: Option<String>,
    /// Base64 media without a data URI prefix. Prefer path for large files.
    pub base64: Option<String>,
}
pub struct Asset {
    pub id: String,
    pub mime: &'static str,
    pub size: Option<(u32, u32)>,
    pub data: Vec<u8>,
    thumb: Option<Vec<u8>>,
}
pub fn digest(bytes: &[u8]) -> String {
    format!("sha256_{:x}", Sha256::digest(bytes))
}
fn file(path: &str, access: &Access) -> Result<Vec<u8>> {
    let root = access.import_root.as_ref().ok_or_else(|| {
        Error::Forbidden("File import disabled. Set --import-root or use inline data.".into())
    })?;
    let file = Path::new(path);
    check(
        !path.contains([':', '\0'])
            && file
                .components()
                .all(|x| matches!(x, std::path::Component::Normal(_))),
        "Expected a relative file under the import root",
    )?;
    let full = root.join(file).canonicalize()?;
    if !full.starts_with(root) {
        return Err(Error::Forbidden("File outside import root".into()));
    }
    check(full.is_file(), "Expected a regular file")?;
    let f = fs::File::open(full)?;
    check(f.metadata()?.len() <= MAX_BYTES as u64, "File too large")?;
    let mut bytes = Vec::new();
    f.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes)?;
    Ok(bytes)
}
type MediaInfo = (&'static str, Option<(u32, u32)>, Option<Vec<u8>>);
fn media(data: &[u8]) -> Result<MediaInfo> {
    if let Ok(fmt) = image::guess_format(data) {
        let mime = match fmt {
            ImageFormat::Jpeg => "image/jpeg",
            ImageFormat::Png => "image/png",
            ImageFormat::WebP => "image/webp",
            ImageFormat::Gif => "image/gif",
            _ => return Err(invalid("Unsupported image format")),
        };
        let (w, h) = ImageReader::with_format(Cursor::new(data), fmt)
            .into_dimensions()
            .map_err(|_| invalid("Invalid image header"))?;
        check(
            w > 0 && h > 0 && w <= 8192 && h <= 8192 && u64::from(w) * u64::from(h) <= 16_000_000,
            "Image exceeds 8192 per side or 16 MP",
        )?;
        let mut decoder = ImageReader::with_format(Cursor::new(data), fmt);
        let mut limits = Limits::default();
        limits.max_alloc = Some(128 * 1024 * 1024);
        limits.max_image_height = Some(8192);
        limits.max_image_width = Some(8192);
        decoder.limits(limits);
        let mut decoder = decoder
            .into_decoder()
            .map_err(|_| invalid("Cannot decode image within limits"))?;
        let orientation = image::ImageDecoder::orientation(&mut decoder)
            .unwrap_or(image::metadata::Orientation::NoTransforms);
        let mut image = image::DynamicImage::from_decoder(decoder)
            .map_err(|_| invalid("Cannot decode image"))?;
        image.apply_orientation(orientation);
        let size = (image.width(), image.height());
        let mut thumb = image.thumbnail(800, 800).to_rgba8();
        for p in thumb.pixels_mut() {
            let a = p[3] as u16;
            for chan in &mut p.0[..3] {
                *chan = ((*chan as u16 * a + 255 * (255 - a)) / 255) as u8;
            }
            p[3] = 255;
        }
        let mut jpeg = Vec::new();
        JpegEncoder::new_with_quality(&mut jpeg, 86)
            .encode_image(&image::DynamicImage::ImageRgba8(thumb).to_rgb8())
            .map_err(|_| invalid("Thumbnail generation failed"))?;
        return Ok((mime, Some(size), Some(jpeg)));
    }
    let mime = if data.len() >= 16
        && &data[4..8] == b"ftyp"
        && matches!(
            &data[8..12],
            b"mp41" | b"mp42" | b"isom" | b"iso2" | b"avc1" | b"M4V "
        ) {
        "video/mp4"
    } else if data.len() > 16 && data.starts_with(b"RIFF") && &data[8..12] == b"WAVE" {
        "audio/wav"
    } else if data.len() > 10
        && (data.starts_with(b"ID3") || data[0] == 255 && data[1] & 0xe0 == 0xe0)
    {
        "audio/mpeg"
    } else if data.len() > 12
        && data.starts_with(&[0x1a, 0x45, 0xdf, 0xa3])
        && data[..data.len().min(256)].windows(4).any(|v| v == b"webm")
    {
        "video/webm"
    } else {
        let s = std::str::from_utf8(data).map_err(|_| {
            invalid("Unsupported media. Use PNG/JPEG/WebP/GIF, MP4/WebM, WAV/MP3 or UTF-8 text")
        })?;
        field(s, "text", MAX_TEXT, true)?;
        check(s.len() <= MAX_TEXT, "Text exceeds 64 KiB")?;
        "text/plain"
    };
    Ok((mime, None, None))
}
impl Artifact {
    pub fn prepare(self, access: &Access) -> Result<Asset> {
        let modes = [
            self.text.is_some(),
            self.asset_id.is_some(),
            self.path.is_some(),
            self.base64.is_some(),
        ];
        check(
            modes.into_iter().filter(|x| *x).count() == 1,
            "Supply exactly one artifact field",
        )?;
        if let Some(id) = self.asset_id {
            field(&id, "asset_id", 80, true)?;
            return Ok(Asset {
                id,
                mime: "",
                size: None,
                data: vec![],
                thumb: None,
            });
        }
        let text = self.text.is_some();
        let data = if let Some(s) = self.text {
            s.into_bytes()
        } else if let Some(p) = self.path {
            file(&p, access)?
        } else {
            B64.decode(self.base64.unwrap_or_default())
                .map_err(|_| invalid("Invalid base64"))?
        };
        check(
            !data.is_empty() && data.len() <= MAX_BYTES,
            "Asset size must be 1 byte..24 MiB",
        )?;
        let (mime, size, thumb) = if text {
            check(data.len() <= MAX_TEXT, "Text exceeds 64 KiB")?;
            field(
                std::str::from_utf8(&data).map_err(|_| invalid("Bad text"))?,
                "text",
                MAX_TEXT,
                true,
            )?;
            ("text/plain", None, None)
        } else {
            media(&data)?
        };
        Ok(Asset {
            id: digest(&data),
            mime,
            size,
            data,
            thumb,
        })
    }
}
impl Asset {
    pub fn insert(&self, c: &Connection) -> Result<()> {
        if self.data.is_empty() {
            if !c
                .prepare("SELECT 1 FROM assets WHERE id=?")?
                .exists([&self.id])?
            {
                return Err(Error::Missing("asset".into()));
            }
        } else {
            c.execute(
                "INSERT INTO assets(id,mime,bytes,width,height,created,thumb,body)
                VALUES(?,?,?,?,?,?,?,?) ON CONFLICT(id) DO NOTHING",
                params![
                    self.id,
                    self.mime,
                    self.data.len(),
                    self.size.map(|v| v.0),
                    self.size.map(|v| v.1),
                    now(),
                    self.thumb,
                    self.data
                ],
            )?;
        }
        Ok(())
    }
}
pub fn preview(c: &Connection, id: &str) -> Result<Value> {
    let mut info=one(c,"SELECT json_object('asset_id',id,'mime',mime,'bytes',bytes,'width',width,'height',height) FROM assets WHERE id=?",[id],"asset")?;
    let mime = info["mime"].as_str().unwrap_or("");
    if mime.starts_with("image/") {
        let data: Vec<u8> =
            c.query_row("SELECT thumb FROM assets WHERE id=?", [id], |r| r.get(0))?;
        info["image"] = json!({"mimeType":"image/jpeg","data":B64.encode(data)});
    } else if mime == "text/plain" {
        let data: Vec<u8> =
            c.query_row("SELECT body FROM assets WHERE id=?", [id], |r| r.get(0))?;
        info["text"] = json!(String::from_utf8_lossy(&data));
    }
    Ok(info)
}
