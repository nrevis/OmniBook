//! Artwork lives beside a paragraph, never inside the canonical book text.
//! Only the bounded, normalized PNGs returned by the extractor are accepted.
use base64::{engine::general_purpose::STANDARD, Engine};
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, ColorImage, Context, CursorIcon, FontId, Key, Rect, Sense,
    TextureHandle, Ui, Vec2,
};
use omni_book_core::Document;
use std::io::Cursor;
use std::sync::mpsc;

const PREFIX: &str = "data:image/png;base64,";
const MAX_BYTES: usize = 1024 * 1024;
const MAX_EDGE: u32 = 1024;
const PREVIEW: u32 = 384;
const MAX_IMAGES: usize = 30;
const GAP: f32 = 10.0;

// Reserve the same space before and after the bitmap arrives. Inspect just
// the signature and IHDR here; image checks the full stream on the worker.
fn dimensions(url: &str) -> Option<Vec2> {
    let encoded = url.strip_prefix(PREFIX)?;
    if encoded.len() > MAX_BYTES.div_ceil(3) * 4 {
        return None;
    }
    let mut header = [0; 24];
    STANDARD
        .decode_slice(encoded.get(..32)?, &mut header)
        .ok()?;
    if &header[..16] != b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR" {
        return None;
    }
    let w = u32::from_be_bytes(header[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(header[20..24].try_into().ok()?);
    ((1..=MAX_EDGE).contains(&w) && (1..=MAX_EDGE).contains(&h)).then_some(vec2(w as f32, h as f32))
}

fn decode(url: &str, preview: bool) -> Option<ColorImage> {
    dimensions(url)?;
    let bytes = STANDARD.decode(url.strip_prefix(PREFIX)?).ok()?;
    if bytes.len() > MAX_BYTES {
        return None;
    }
    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), image::ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_EDGE);
    limits.max_image_height = Some(MAX_EDGE);
    limits.max_alloc = Some(16 * 1024 * 1024);
    reader.limits(limits);
    let mut raster = reader.decode().ok()?;
    if preview && raster.width().max(raster.height()) > PREVIEW {
        raster = raster.thumbnail(PREVIEW, PREVIEW);
    }
    let pixels = raster.into_rgba8();
    let size = [pixels.width() as usize, pixels.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, &pixels))
}

struct Job {
    url: String,
    preview: bool,
    reply: mpsc::Sender<Option<ColorImage>>,
}

// A single worker per illustrated book. Jobs are submitted only for visible
// tiles. A texture is uploaded on the UI thread when the tile is still visible.
fn worker(ctx: Context) -> mpsc::SyncSender<Job> {
    let (tx, rx) = mpsc::sync_channel::<Job>(4);
    let _ = std::thread::Builder::new()
        .name("book-png".into())
        .spawn(move || {
            while let Ok(job) = rx.recv() {
                if job.reply.send(decode(&job.url, job.preview)).is_ok() {
                    ctx.request_repaint();
                }
            }
        });
    tx
}

#[derive(Default)]
enum Raster {
    #[default]
    Empty,
    Pending(mpsc::Receiver<Option<ColorImage>>),
    Ready(TextureHandle),
    Broken,
}

impl Raster {
    fn request(
        &mut self,
        ctx: &Context,
        loader: &mut Option<mpsc::SyncSender<Job>>,
        url: &str,
        preview: bool,
    ) {
        if matches!(self, Self::Empty) {
            let tx = loader.get_or_insert_with(|| worker(ctx.clone()));
            let (reply, result) = mpsc::channel();
            let job = Job {
                url: url.into(),
                preview,
                reply,
            };
            match tx.try_send(job) {
                Ok(()) => *self = Self::Pending(result),
                Err(mpsc::TrySendError::Disconnected(_)) => *self = Self::Broken,
                Err(mpsc::TrySendError::Full(_)) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(40));
                }
            }
        }
        if let Self::Pending(rx) = self {
            match rx.try_recv() {
                Ok(Some(bitmap)) => {
                    *self = Self::Ready(ctx.load_texture(
                        "book-picture",
                        bitmap,
                        egui::TextureOptions::LINEAR,
                    ));
                }
                Ok(None) | Err(mpsc::TryRecvError::Disconnected) => *self = Self::Broken,
                Err(mpsc::TryRecvError::Empty) => (),
            }
        }
    }

    fn draw(&self, ui: &Ui, rect: Rect) {
        let painter = ui.painter_at(rect);
        match self {
            Self::Ready(handle) => {
                painter.image(
                    handle.id(),
                    rect,
                    Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
                    Color32::WHITE,
                );
            }
            other => {
                let text = if matches!(other, Self::Broken) {
                    "Нет изображения"
                } else {
                    "…"
                };
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    text,
                    FontId::proportional(14.),
                    ui.visuals().text_color(),
                );
            }
        }
    }
}

struct Entry {
    source: usize,
    at: usize,
    size: Vec2,
    preview: Raster,
}

struct Viewer {
    index: usize,
    zoom: f32,
    pan: Vec2,
    bitmap: Raster,
}

impl Viewer {
    fn new(index: usize) -> Self {
        Self {
            index,
            zoom: 1.,
            pan: Vec2::ZERO,
            bitmap: Raster::Empty,
        }
    }

    fn scale(&mut self, factor: f32, focus: Vec2) {
        let next = (self.zoom * factor).clamp(1., 6.);
        self.pan = focus + (self.pan - focus) * (next / self.zoom);
        self.zoom = next;
    }

    fn bounds(&mut self, canvas: Rect, size: Vec2) -> Rect {
        let scaled = fit(size, canvas.size()) * self.zoom;
        let limit = ((scaled - canvas.size()) * 0.5).max(Vec2::ZERO);
        self.pan = self.pan.clamp(-limit, limit);
        Rect::from_center_size(canvas.center() + self.pan, scaled)
    }
}

fn fit(size: Vec2, area: Vec2) -> Vec2 {
    size * (area.x / size.x).min(area.y / size.y)
}

// At most 30 previews (384 px each) and one enlarged picture (1024 px).
// Switching books drops the handles and the worker's sender.
pub(super) struct Pictures {
    entries: Vec<Entry>,
    loader: Option<mpsc::SyncSender<Job>>,
    viewer: Option<Viewer>,
}

impl Pictures {
    pub(super) fn new(doc: &Document) -> Self {
        let mut entries: Vec<_> = doc
            .images
            .iter()
            .take(MAX_IMAGES)
            .enumerate()
            .filter_map(|(source, (at, url, _))| {
                if !doc.body.is_char_boundary(*at) {
                    return None;
                }
                Some(Entry {
                    source,
                    at: *at,
                    size: dimensions(url)?,
                    preview: Raster::Empty,
                })
            })
            .collect();
        entries.sort_by_key(|e| e.at);
        Self {
            entries,
            loader: None,
            viewer: None,
        }
    }

    fn range(&self, at: usize) -> std::ops::Range<usize> {
        self.entries.partition_point(|e| e.at < at)..self.entries.partition_point(|e| e.at <= at)
    }

    pub(super) fn height(&self, at: usize, width: f32, max_height: f32) -> f32 {
        let range = self.range(at);
        if range.is_empty() || width <= 0. || max_height <= 0. {
            return 0.;
        }
        let count = visible_count(width, range.len());
        let tile = (width - GAP * (count - 1) as f32) / count as f32;
        let natural = self.entries[range]
            .iter()
            .take(count)
            .map(|e| tile * e.size.y / e.size.x)
            .fold(0., f32::max);
        (natural.clamp(48., 240.) + GAP).min(max_height)
    }

    pub(super) fn is_open(&self) -> bool {
        self.viewer.is_some()
    }

    pub(super) fn open(&mut self, at: usize) {
        if !self.entries.is_empty() {
            let index = self.entries.partition_point(|e| e.at < at) % self.entries.len();
            self.viewer = Some(Viewer::new(index));
        }
    }

    pub(super) fn paint(
        &mut self,
        ui: &mut Ui,
        doc: &Document,
        at: usize,
        rect: Rect,
        accent: Color32,
    ) {
        let range = self.range(at);
        if range.is_empty() || !rect.is_positive() || !ui.is_rect_visible(rect) {
            return;
        }
        let count = visible_count(rect.width(), range.len());
        let gap = GAP.min(rect.height() * 0.15);
        let width = (rect.width() - GAP * (count - 1) as f32) / count as f32;
        let slot = vec2(width, rect.height() - gap);
        // Keep portrait thumbnails together, even inside a very wide column.
        let sizes: Vec<_> = self.entries[range.clone()]
            .iter()
            .take(count)
            .map(|e| fit(e.size, slot))
            .collect();
        let occupied = sizes.iter().map(|s| s.x).sum::<f32>() + GAP * (count - 1) as f32;
        let mut x = rect.center().x - occupied * 0.5;
        let hidden = range.len() - count;
        for (i, size) in sizes.into_iter().enumerate() {
            let index = range.start + i;
            let e = &mut self.entries[index];
            let tile =
                Rect::from_center_size(pos2(x + size.x * 0.5, rect.top() + slot.y * 0.5), size);
            x += size.x + GAP;
            let visible = tile.intersect(ui.clip_rect());
            if !visible.is_positive() {
                continue;
            }
            let (_, url, alt) = &doc.images[e.source];
            let response = ui
                .interact(
                    visible,
                    ui.id().with(("book-picture", index)),
                    Sense::click(),
                )
                .on_hover_cursor(CursorIcon::ZoomIn);
            response.widget_info(|| {
                let label = if alt.trim().is_empty() {
                    format!("Иллюстрация {}", index + 1)
                } else {
                    alt.clone()
                };
                egui::WidgetInfo::labeled(egui::WidgetType::ImageButton, true, label)
            });
            let painter = ui.painter_at(rect);
            painter.rect_filled(tile, 2, accent.gamma_multiply(0.06));
            e.preview.request(ui.ctx(), &mut self.loader, url, true);
            e.preview.draw(ui, tile);
            if response.hovered() || response.has_focus() {
                painter.rect_stroke(tile.expand(1.), 3, (1.5, accent), egui::StrokeKind::Inside);
            }
            if hidden > 0 && i + 1 == count && tile.width() > 46. && tile.height() > 30. {
                let badge =
                    Rect::from_center_size(tile.right_bottom() - vec2(24., 17.), vec2(40., 24.));
                painter.rect_filled(badge, 6, Color32::from_black_alpha(180));
                painter.text(
                    badge.center(),
                    Align2::CENTER_CENTER,
                    format!("+{hidden}"),
                    FontId::proportional(14.),
                    Color32::WHITE,
                );
            }
            if response.clicked() {
                self.viewer = Some(Viewer::new(index));
                ui.ctx().request_repaint();
            }
            response.on_hover_ui(|ui| {
                if !alt.trim().is_empty() {
                    ui.label(alt);
                }
                ui.label("Увеличить · I");
            });
        }
    }

    pub(super) fn show(&mut self, ctx: &Context, doc: &Document) {
        let Some(view) = &mut self.viewer else {
            return;
        };
        let count = self.entries.len();
        let previous = (view.index, view.zoom);
        let (mut close, mut prev, mut next, mut reset, mut zoom) = ctx.input(|i| {
            (
                i.key_pressed(Key::Escape),
                i.key_pressed(Key::ArrowLeft) || i.key_pressed(Key::PageUp),
                i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::PageDown),
                i.key_pressed(Key::Num0),
                if i.key_pressed(Key::Plus) || i.key_pressed(Key::Equals) {
                    1.25
                } else if i.key_pressed(Key::Minus) {
                    0.8
                } else {
                    1.
                },
            )
        });
        let dark = ctx.style().visuals.dark_mode;
        let (paper, panel) = if dark {
            (Color32::from_rgb(27, 31, 34), Color32::from_rgb(34, 40, 44))
        } else {
            (
                Color32::from_rgb(250, 247, 239),
                Color32::from_rgb(242, 239, 230),
            )
        };
        egui::TopBottomPanel::top("picture-controls")
            .frame(egui::Frame::new().fill(panel).inner_margin(10))
            .show(ctx, |ui| {
                ui.spacing_mut().interact_size.y = 30.;
                ui.spacing_mut().button_padding = vec2(9., 5.);
                ui.style_mut()
                    .text_styles
                    .insert(egui::TextStyle::Button, FontId::proportional(14.5));
                ui.horizontal(|ui| {
                    let step = |icon| {
                        egui::Button::new(egui::RichText::new(icon).size(20.))
                            .min_size(vec2(32., 30.))
                    };
                    close |= ui
                        .button("‹ К тексту")
                        .on_hover_text("Вернуться к книге · Esc")
                        .clicked();
                    if count > 1 {
                        ui.separator();
                        prev |= ui
                            .add_enabled(view.index > 0, step("‹"))
                            .on_hover_text("Предыдущий рисунок")
                            .clicked();
                        ui.label(format!("{} / {count}", view.index + 1));
                        next |= ui
                            .add_enabled(view.index + 1 < count, step("›"))
                            .on_hover_text("Следующий рисунок")
                            .clicked();
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add_enabled(view.zoom < 6., step("+")).clicked() {
                            zoom *= 1.25;
                        }
                        reset |= ui
                            .button(format!("{:.0} %", view.zoom * 100.))
                            .on_hover_text("Вписать в окно · 0")
                            .clicked();
                        if ui.add_enabled(view.zoom > 1., step("−")).clicked() {
                            zoom *= 0.8;
                        }
                    });
                });
            });
        if prev && view.index > 0 {
            *view = Viewer::new(view.index - 1);
        } else if next && view.index + 1 < count {
            *view = Viewer::new(view.index + 1);
        }
        if reset {
            view.zoom = 1.;
            view.pan = Vec2::ZERO;
        } else if zoom != 1. {
            view.scale(zoom, Vec2::ZERO);
        }
        let e = &self.entries[view.index];
        let (_, url, alt) = &doc.images[e.source];
        view.bitmap.request(ctx, &mut self.loader, url, false);
        if !alt.trim().is_empty() {
            egui::TopBottomPanel::bottom("picture-caption")
                .frame(egui::Frame::new().fill(panel).inner_margin(10))
                .show(ctx, |ui| {
                    let color = if dark {
                        Color32::from_rgb(192, 220, 211)
                    } else {
                        Color32::from_rgb(35, 83, 75)
                    };
                    ui.add(
                        egui::Label::new(egui::RichText::new(alt).size(15.).color(color))
                            .truncate(),
                    )
                    .on_hover_text(alt);
                });
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(paper).inner_margin(14))
            .show(ctx, |ui| {
                let area = ui.available_rect_before_wrap();
                if !area.is_positive() {
                    return;
                }
                let response = ui.allocate_rect(area, Sense::click_and_drag());
                if let Some(point) = response.hover_pos() {
                    let (wheel, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
                    if wheel != 0. || pinch != 1. {
                        view.scale((wheel * 0.004).exp() * pinch, point - area.center());
                    }
                    if response.double_clicked() {
                        let step = if view.zoom > 1. { 1. / view.zoom } else { 2. };
                        view.scale(step, point - area.center());
                    }
                }
                if response.dragged() {
                    view.pan += response.drag_delta();
                }
                response.on_hover_cursor(if view.zoom > 1. {
                    CursorIcon::Grab
                } else {
                    CursorIcon::ZoomIn
                });
                let bounds = view.bounds(area, e.size);
                if matches!(view.bitmap, Raster::Pending(_))
                    && matches!(e.preview, Raster::Ready(_))
                {
                    e.preview.draw(ui, bounds);
                } else {
                    view.bitmap.draw(ui, bounds);
                }
            });
        if close {
            self.viewer = None;
            ctx.request_repaint();
        } else if previous != (view.index, view.zoom) {
            // Controls precede the canvas. Refresh their count and zoom label.
            ctx.request_repaint();
        }
    }
}

fn visible_count(width: f32, count: usize) -> usize {
    count.min((width / 105.).clamp(1., 3.) as usize)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, RawInput};

    fn png(width: u32, height: u32) -> String {
        let bitmap = image::RgbaImage::from_pixel(width, height, image::Rgba([56u8, 80, 120, 255]));
        let mut bytes = Cursor::new(Vec::new());
        bitmap
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        format!("{PREFIX}{}", STANDARD.encode(bytes.into_inner()))
    }

    fn document() -> Document {
        let mut doc = Document::plain("Снег\nЛёд\n".as_bytes().to_vec(), true).unwrap();
        let data = png(96, 64);
        doc.images = vec![
            (9, data.clone(), "Три".into()),
            (0, data.clone(), "Один".into()),
            (0, data, "Два".into()),
        ];
        doc
    }

    #[test]
    fn only_bounded_normalized_rasters_are_decoded() {
        let valid = png(768, 384);
        assert_eq!(decode(&valid, true).unwrap().size, [384, 192]);
        assert_eq!(decode(&valid, false).unwrap().size, [768, 384]);
        for bad in [
            "https://example.invalid/a.png",
            "file:///tmp/foo",
            "data:image/svg+xml;base64,abc",
            "data:image/png;base64,🦀",
            &png(1, 1025),
            &valid[..PREFIX.len() + 32],
        ] {
            assert!(decode(bad, false).is_none());
        }
    }

    #[test]
    fn rows_are_limited_sorted_and_anchor_nearest_picture_without_moving_text() {
        let mut doc = document();
        let data = png(8, 12);
        doc.images.push((1, data.clone(), String::new())); // inside a Cyrillic character
        doc.images
            .extend((0..40).map(|_| (9, data.clone(), String::new())));
        let mut pics = Pictures::new(&doc);
        assert!(pics.entries.len() <= MAX_IMAGES);
        assert_eq!(pics.range(0), 0..2);
        assert_eq!(pics.entries[0].source, 1);
        assert_eq!(pics.entries[1].source, 2);
        assert_eq!(pics.height(1, 600., 300.), 0.);
        assert_eq!(pics.height(9, 600., 57.), 57.);
        assert!(pics.height(0, 600., 320.) > 57.);
        pics.open(1);
        assert_eq!(pics.viewer.as_ref().unwrap().index, 2);
        pics.open(10);
        assert_eq!(pics.viewer.as_ref().unwrap().index, 0);
        assert!(pics.loader.is_none());
        assert_eq!(doc.body, "Снег\nЛёд");
    }

    #[test]
    fn zoom_preserves_aspect_and_limits_pan_to_the_visible_rectangle() {
        let mut view = Viewer::new(0);
        let canvas = Rect::from_min_size(pos2(10., 20.), vec2(400., 300.));
        let size = vec2(800., 400.);
        assert_eq!(view.bounds(canvas, size).size(), vec2(400., 200.));
        view.scale(2., vec2(30., 5.));
        assert_eq!(view.pan, vec2(-30., -5.));
        view.pan = vec2(1000., -2000.);
        let image = view.bounds(canvas, size);
        assert_eq!(image.left(), canvas.left());
        assert_eq!(image.bottom(), canvas.bottom());
        view.scale(0.1, Vec2::ZERO);
        assert_eq!(view.bounds(canvas, size).center(), canvas.center());
    }

    #[test]
    fn visible_thumbnail_opens_and_keyboard_moves_between_images_and_back() {
        let doc = document();
        let mut pics = Pictures::new(&doc);
        let ctx = Context::default();
        let slot = Rect::from_min_size(pos2(30., 30.), vec2(300., 110.));
        let frame = |pics: &mut Pictures, events: Vec<Event>, visible: bool| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(420., 320.))),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                if pics.is_open() {
                    pics.show(ctx, &doc);
                } else {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.allocate_rect(ui.available_rect_before_wrap(), Sense::click_and_drag());
                        if !visible {
                            ui.set_clip_rect(Rect::from_min_size(
                                pos2(20., 160.),
                                vec2(200., 120.),
                            ));
                        }
                        pics.paint(ui, &doc, 0, slot, Color32::DARK_GREEN);
                    });
                }
            });
        };
        frame(&mut pics, vec![], false);
        assert!(pics.loader.is_none());
        frame(&mut pics, vec![], true);
        assert!(pics.loader.is_some());
        let target = pos2(108., 80.);
        let pointer = |pressed| Event::PointerButton {
            pos: target,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(
            &mut pics,
            vec![Event::PointerMoved(target), pointer(true)],
            true,
        );
        frame(&mut pics, vec![pointer(false)], true);
        assert!(pics.is_open());
        let key = |key| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        frame(&mut pics, vec![key(Key::ArrowRight)], true);
        assert_eq!(pics.viewer.as_ref().unwrap().index, 1);
        frame(&mut pics, vec![key(Key::Escape)], true);
        assert!(!pics.is_open());
    }
}
