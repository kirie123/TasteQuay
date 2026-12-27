//! Small, deterministic comparison sheets. No fonts, renderer process or cache directory.
use crate::{check, invalid, Error, Result, Store};
use image::{codecs::jpeg::JpegEncoder, imageops, Rgb, RgbImage};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};
use std::{fs::File, io::Write, path::Path};

// 5 x 7 uppercase A..L. Labels use the review's frozen presentation order.
const LETTERS: [[u8; 7]; 12] = [
    [14, 17, 17, 31, 17, 17, 17],
    [30, 17, 17, 30, 17, 17, 30],
    [15, 16, 16, 16, 16, 16, 15],
    [30, 17, 17, 17, 17, 17, 30],
    [31, 16, 16, 30, 16, 16, 31],
    [31, 16, 16, 30, 16, 16, 16],
    [15, 16, 16, 23, 17, 17, 15],
    [17, 17, 17, 31, 17, 17, 17],
    [31, 4, 4, 4, 4, 4, 31],
    [7, 2, 2, 2, 2, 18, 12],
    [17, 18, 20, 24, 20, 18, 17],
    [16, 16, 16, 16, 16, 16, 31],
];

pub fn compose(c: &Connection, cards: &[Value]) -> Result<Vec<u8>> {
    let n = cards.len() as u32;
    check((1..=12).contains(&n), "Invalid number of cards")?;
    let columns = match n {
        1..=3 => n,
        4 => 2,
        5..=9 => 3,
        _ => 4,
    };
    let rows = n.div_ceil(columns);
    let w = if n == 1 {
        820
    } else {
        (1620 / columns).min(750)
    };
    let h = (w * 4 / 3 + 48).min(2250 / rows);
    let mut out = RgbImage::from_pixel(w * columns, h * rows, Rgb([244, 245, 243]));
    for (i, card) in cards.iter().enumerate() {
        let data: Option<Vec<u8>> = c.query_row(
            "SELECT thumb FROM assets WHERE id=?",
            [card["asset_id"].as_str()],
            |r| r.get(0),
        )?;
        let src = image::load_from_memory_with_format(
            &data.ok_or_else(|| invalid("A comparison sheet requires all images"))?,
            image::ImageFormat::Jpeg,
        )
        .map_err(|_| invalid("Invalid thumbnail"))?;
        let tile = src.thumbnail(w - 24, h - 62).to_rgb8();
        let x = i as u32 % columns * w;
        let y = i as u32 / columns * h;
        imageops::replace(
            &mut out,
            &tile,
            i64::from(x + (w - tile.width()) / 2),
            i64::from(y + 48 + (h - 56 - tile.height()) / 2),
        );
        for dy in 0..36 {
            for dx in 0..36 {
                let ink = (8..28).contains(&dx)
                    && (4..32).contains(&dy)
                    && LETTERS[i][((dy - 4) / 4) as usize] & (16 >> ((dx - 8) / 4)) != 0;
                out.put_pixel(
                    x + w / 2 - 18 + dx,
                    y + 6 + dy,
                    if ink {
                        Rgb([243, 253, 210])
                    } else {
                        Rgb([27, 55, 49])
                    },
                );
            }
        }
    }
    let mut jpg = vec![];
    JpegEncoder::new_with_quality(&mut jpg, 87)
        .encode_image(&out)
        .map_err(|_| invalid("Could not encode sheet"))?;
    Ok(jpg)
}
impl Store {
    /// Explicit export is CLI-only. An agent's tool input cannot choose a path to overwrite.
    pub fn export(&self, id: &str, dest: &Path) -> Result<Value> {
        let mut c = self.connection()?;
        let tx = c.transaction()?;
        let body: Vec<u8> = if id.starts_with("rev_") {
            let review = crate::sessions::board(&tx, id, false)?;
            compose(&tx, review["cards"].as_array().unwrap())?
        } else {
            let data: Vec<u8> = tx
                .query_row("SELECT body FROM assets WHERE id=?", [id], |r| r.get(0))
                .optional()?
                .ok_or_else(|| Error::Missing("asset".into()))?;
            check(
                crate::assets::digest(&data) == id,
                "Asset checksum mismatch",
            )?;
            data
        };
        tx.commit()?;
        let mut f = File::create_new(dest)?;
        f.write_all(&body)?;
        f.sync_all()?;
        Ok(json!({"path":dest,"bytes":body.len(),"id":id}))
    }
}
