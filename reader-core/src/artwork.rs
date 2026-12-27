//! Only bounded, re-encoded rasters reach a window. A missing, unsupported or
//! corrupt image must never prevent reading the surrounding paragraphs.
use super::{attr, href, Extracted, Node, MIB};
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};
use std::io::Cursor;

pub(super) fn binary(raw: &str, limit: usize) -> Option<Vec<u8>> {
    if raw.len() > limit * 3 / 2 {
        return None;
    }
    let encoded = raw
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect::<Vec<_>>();
    let bytes = STANDARD.decode(encoded).ok()?;
    (bytes.len() <= limit).then_some(bytes)
}

fn raster(data: &[u8], pixels: &mut u64, limit: u64) -> Option<DynamicImage> {
    let mut reader = ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .ok()?;
    match reader.format()? {
        ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::Gif | ImageFormat::WebP => (),
        _ => return None,
    }
    let mut bounds = Limits::default();
    bounds.max_image_width = Some(8192);
    bounds.max_image_height = Some(8192);
    bounds.max_alloc = Some(128 * MIB as u64);
    reader.limits(bounds);
    let mut decoder = reader.into_decoder().ok()?;
    let (w, h) = decoder.dimensions();
    let count = u64::from(w) * u64::from(h);
    if count == 0 || count > limit.min(*pixels) || decoder.total_bytes() > 96 * MIB as u64 {
        return None;
    }
    *pixels -= count;
    let orientation = decoder.orientation().ok();
    let mut img = DynamicImage::from_decoder(decoder).ok()?;
    if let Some(value) = orientation {
        img.apply_orientation(value);
    }
    Some(img)
}

fn thumbnail(img: DynamicImage, width: u32, height: u32) -> DynamicImage {
    if img.width() <= width && img.height() <= height {
        img
    } else {
        img.thumbnail(width, height)
    }
}

fn png(img: &DynamicImage) -> Option<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

pub(super) fn cover(data: Vec<u8>) -> Option<Vec<u8>> {
    let mut budget = 24_000_000;
    let img = raster(&data, &mut budget, 24_000_000)?;
    png(&DynamicImage::ImageRgb8(
        thumbnail(img, 144, 210).into_rgb8(),
    ))
}

pub(super) struct Budget {
    source: usize,
    output: usize,
    pixels: u64,
    attempts: usize,
}

impl Budget {
    pub(super) fn new() -> Self {
        Self {
            source: 24 * MIB,
            output: 3 * MIB,
            pixels: 36_000_000,
            attempts: 48,
        }
    }

    pub(super) fn add(
        &mut self,
        out: &mut Extracted,
        node: Node<'_, '_>,
        load: &mut dyn FnMut(&str, usize) -> Option<Vec<u8>>,
    ) -> Option<()> {
        if self.attempts == 0
            || self.source == 0
            || self.output < 512
            || self.pixels == 0
            || out.images.len() >= 30
        {
            return None;
        }
        self.attempts -= 1;
        let src = node.attribute("src").unwrap_or_else(|| href(node));
        if src.is_empty() || src.len() > 2048 {
            return None;
        }
        let bytes = load(src, self.source.min(5 * MIB))?;
        self.source -= bytes.len();
        let mut img = raster(&bytes, &mut self.pixels, 10_000_000)?;
        for edge in [1024, 512, 256] {
            img = thumbnail(img, edge, edge);
            let bytes = png(&img)?;
            if bytes.len() <= self.output.min(MIB) {
                self.output -= bytes.len();
                let data = format!("data:image/png;base64,{}", STANDARD.encode(bytes));
                let alt = if node.attribute("alt").is_some() {
                    "alt"
                } else {
                    "title"
                };
                out.images
                    .push((out.paragraphs.len(), data, attr(node, alt, 240)));
                break;
            }
        }
        Some(())
    }
}
