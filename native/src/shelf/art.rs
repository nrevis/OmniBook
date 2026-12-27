//! Draw only the visible rows. Decode bounded thumbnails off the UI thread.
use super::index::Item;
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, ColorImage, Context, FontId, Painter, Pos2, Rect, Stroke,
    TextureHandle, Ui,
};
use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::mpsc;

fn thumbnail(path: &Path) -> Option<ColorImage> {
    const LIMIT: u64 = 8 * 1024 * 1024;
    let file = std::fs::File::open(path).ok()?;
    let mut bytes = vec![];
    if !file.metadata().ok()?.is_file()
        || file.take(LIMIT + 1).read_to_end(&mut bytes).ok()? as u64 > LIMIT
    {
        return None;
    }
    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), image::ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(32 * 1024 * 1024);
    reader.limits(limits);
    let pixels = reader.decode().ok()?.thumbnail(320, 448).into_rgba8();
    let size = [pixels.width() as usize, pixels.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, &pixels))
}

struct Loader {
    tx: mpsc::SyncSender<(String, PathBuf)>,
    rx: mpsc::Receiver<(String, Option<ColorImage>)>,
}

impl Loader {
    fn new(ctx: Context) -> Self {
        let (tx, jobs) = mpsc::sync_channel::<(String, PathBuf)>(12);
        let (reply, rx) = mpsc::channel();
        std::thread::spawn(move || {
            while let Ok((id, path)) = jobs.recv() {
                if reply.send((id, thumbnail(&path))).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        Self { tx, rx }
    }
}

#[derive(Default)]
pub(super) struct Gallery {
    loader: Option<Loader>,
    // Cache missing covers as well as textures, otherwise every repaint
    // would repeat file lookups for the same visible books.
    cache: HashMap<String, (u64, Option<TextureHandle>)>,
    frame: u64,
}

impl Gallery {
    pub fn begin(&mut self, ctx: &Context) {
        if self.cache.len() > 96 {
            self.cache.retain(|_, (seen, _)| *seen == self.frame);
        }
        self.frame += 1;
        if let Some(loader) = &self.loader {
            while let Ok((id, bitmap)) = loader.rx.try_recv() {
                if let Some((_, tex)) = self.cache.get_mut(&id) {
                    *tex = bitmap.map(|img| {
                        ctx.load_texture("book-cover", img, egui::TextureOptions::LINEAR)
                    });
                }
            }
        }
    }

    fn cover(&mut self, painter: &Painter, area: Rect, item: &Item) {
        if let Some((seen, texture)) = self.cache.get_mut(&item.id) {
            *seen = self.frame;
            if let Some(tex) = texture {
                let size = tex.size_vec2();
                let scale = (area.width() / size.x).min(area.height() / size.y);
                let box_rect = Rect::from_center_size(area.center(), size * scale);
                painter.image(
                    tex.id(),
                    box_rect,
                    Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
                    Color32::WHITE,
                );
                return;
            }
        } else if let Some(path) = &item.thumb {
            let tx = &self
                .loader
                .get_or_insert_with(|| Loader::new(painter.ctx().clone()))
                .tx;
            if tx.try_send((item.id.clone(), path.clone())).is_ok() {
                self.cache.insert(item.id.clone(), (self.frame, None));
            }
        }
        let tones = [
            [58, 95, 103],
            [103, 74, 84],
            [68, 87, 126],
            [82, 98, 79],
            [122, 85, 60],
            [85, 74, 112],
        ];
        let [r, g, b] = tones[item.id.as_bytes()[0] as usize % tones.len()];
        painter.rect_filled(area, 4., Color32::from_rgb(r, g, b));
        painter.vline(
            area.left() + area.width() * 0.07,
            area.y_range(),
            Stroke::new(1.5_f32, Color32::from_white_alpha(48)),
        );
        let radius = area.width() * 0.29;
        let origin = area.center() + vec2(area.width() * 0.027, 0.);
        painter.circle_stroke(
            origin,
            radius,
            Stroke::new(1_f32, Color32::from_white_alpha(90)),
        );
        let initial = item
            .title
            .chars()
            .find(|c| c.is_alphanumeric())
            .unwrap_or('·');
        painter.text(
            origin,
            Align2::CENTER_CENTER,
            initial.to_uppercase(),
            FontId::proportional(radius * 1.1),
            Color32::from_rgb(241, 235, 216),
        );
    }

    pub fn paint(&mut self, ui: &Ui, rect: Rect, b: &Item, layout: usize, cover: f32) {
        let p = ui.painter_at(rect);
        let grid = layout == 0;
        let muted = caption(ui);
        let text = ui.visuals().strong_text_color();
        let mut area = rect.shrink(8.);
        if layout != 2 {
            let side = if grid {
                cover.min(area.width())
            } else {
                area.height() / 1.4
            };
            let min = if grid {
                pos2(area.center().x - side / 2., area.top())
            } else {
                area.min
            };
            let cover_area = Rect::from_min_size(min, vec2(side, side * 1.4));
            self.cover(&p, cover_area, b);
            if grid {
                area.min.y = cover_area.bottom() + 8.;
            } else {
                area.min.x = cover_area.right() + 12.;
            }
        }
        let title = b.title.clone();
        let inset = if b.marks > 0 {
            let y = if layout == 1 {
                area.center().y - 12.
            } else {
                area.top() + 8.
            };
            let center = pos2(area.left() + 5., y);
            p.add(egui::Shape::convex_polygon(
                vec![
                    center + vec2(-4.5, 0.),
                    center + vec2(0., -5.),
                    center + vec2(4.5, 0.),
                    center + vec2(0., 5.),
                ],
                ui.visuals().hyperlink_color,
                Stroke::NONE,
            ));
            14.
        } else {
            0.
        };
        let right = area.right();
        let x = area.left();
        let width = area.width();
        let fmt = b.fmt.to_uppercase();
        let pct = format!("{}%", b.pct);
        let accent = ui.visuals().hyperlink_color;
        let detail = [&b.author[..], &format!("{} {}", b.series, b.number)]
            .into_iter()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        if grid {
            line(
                &p,
                area.min + vec2(inset, 0.),
                width - inset,
                title,
                14.,
                text,
            );
            line(
                &p,
                area.min + vec2(0., 19.),
                width,
                if detail.is_empty() {
                    fmt.clone()
                } else {
                    detail
                },
                12.,
                muted,
            );
            if !b.author.is_empty() || !b.series.is_empty() {
                line(
                    &p,
                    pos2(x, area.bottom() - 22.),
                    width - 40.,
                    fmt,
                    11.,
                    muted,
                );
            }
            p.text(
                pos2(right, area.bottom() - 22.),
                Align2::RIGHT_TOP,
                pct,
                FontId::proportional(11.),
                muted,
            );
        } else {
            let y = if layout == 1 {
                area.center().y - 21.
            } else {
                area.top()
            };
            line(
                &p,
                pos2(x + inset, y),
                width - 56. - inset,
                title,
                15.,
                text,
            );
            line(&p, pos2(x, y + 21.), width - 56., detail, 12., muted);
            p.text(
                pos2(right, y),
                Align2::RIGHT_TOP,
                fmt,
                FontId::proportional(11.),
                muted,
            );
            p.text(
                pos2(right, y + 20.),
                Align2::RIGHT_TOP,
                pct,
                FontId::proportional(12.),
                muted,
            );
        }
        let track = area.bottom() - 1.;
        p.hline(
            x..=right,
            track,
            Stroke::new(2_f32, ui.visuals().faint_bg_color),
        );
        if b.pct > 0 {
            p.hline(
                x..=x + width * b.pct as f32 / 100.,
                track,
                Stroke::new(2_f32, accent),
            );
        }
    }
}

fn caption(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(195, 204, 217)
    } else {
        Color32::from_rgb(76, 84, 96)
    }
}

fn line(p: &Painter, origin: Pos2, width: f32, text: String, size: f32, color: Color32) {
    let mut job = egui::text::LayoutJob::simple(text, FontId::proportional(size), color, width);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(1.));
    p.galley(origin, p.layout_job(job), color);
}

pub(super) fn branch(ui: &Ui, rect: Rect, title: &str, count: usize, path: Option<&Path>) {
    let painter = ui.painter_at(rect);
    let tinted = ui.visuals().hyperlink_color;
    let muted = caption(ui);
    let start = rect.left_center() + vec2(12., -8.);
    painter.rect_filled(Rect::from_min_size(start, vec2(11., 6.)), 2., tinted);
    painter.rect_filled(
        Rect::from_min_size(start + vec2(0., 3.), vec2(21., 14.)),
        2.,
        tinted,
    );
    let origin = start + vec2(33., if path.is_some() { -9. } else { -1. });
    line(
        &painter,
        origin,
        rect.width() - 120.,
        title.into(),
        15.,
        ui.visuals().strong_text_color(),
    );
    if let Some(p) = path {
        line(
            &painter,
            origin + vec2(0., 20.),
            rect.width() - 120.,
            p.display().to_string(),
            12.,
            muted,
        );
    }
    painter.text(
        rect.right_center() - vec2(13., 0.),
        Align2::RIGHT_CENTER,
        format!("{count}    >"),
        FontId::proportional(14.),
        muted,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_cover_and_damaged_png() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("cover.png");
        std::fs::write(&p, b"bad").unwrap();
        assert!(thumbnail(&p).is_none());
        image::RgbaImage::new(800, 1200).save(&p).unwrap();
        let thumb = thumbnail(&p).unwrap();
        assert!(thumb.width() <= 320 && thumb.height() <= 448);
    }
}
