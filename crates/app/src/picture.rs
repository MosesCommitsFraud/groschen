//! The receipt itself: its pages, to zoom, move and turn.

use crate::theme::{EDGE, Look as _, Type as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use groschen_client::Client;
use groschen_model::FileRef;
use image::RgbaImage;
use std::sync::Arc;
use groschen_intake::invoice::{self, Line};

/// One page that can be shown.
#[derive(Clone, Debug, PartialEq)]
pub struct PageRef {
    /// Which file of the receipt it belongs to.
    pub file: usize,
    /// None: the file has nothing to show.
    pub picture: Option<String>,
    /// An electronic invoice, shown by its values.
    pub invoice: Option<String>,
    pub name: String,
}

/// A picture in exactly the size it is drawn in: scaling down while drawing makes small print flicker.
#[derive(Clone, Debug, PartialEq)]
struct Cut {
    page: String,
    turns: u8,
    width: u32,
    height: u32,
}

pub struct Viewer {
    client: Arc<Client>,
    receipt: String,
    pub pages: Vec<PageRef>,
    pub at: usize,
    full: Option<(String, Arc<RgbaImage>)>,
    lines: Option<(String, Vec<Line>)>,
    problem: Option<String>,
    turns: u8,
    /// Points of the screen per point of the picture; None fits it into the pane.
    zoom: Option<f32>,
    offset: Point<f32>,
    area: Size<f32>,
    scale: f32,
    shown: Option<(Cut, Arc<RenderImage>)>,
    making: Option<Cut>,
    drag: Option<Point<Pixels>>,
}

/// Graphics cards take no larger pictures reliably.
const LARGEST: u32 = 8192;
const MAX_ZOOM: f32 = 8.;

pub fn pages_of(files: &[FileRef]) -> Vec<PageRef> {
    let mut out = vec![];
    for (file, f) in files.iter().enumerate() {
        let pictures = f.pictures();
        if pictures.is_empty() {
            out.push(PageRef { file, picture: None, invoice: (f.kind == "text/xml").then(|| f.id.clone()), name: f.name.clone() });
        }
        out.extend(pictures.into_iter().map(|p| PageRef { file, picture: Some(p.into()), invoice: None, name: f.name.clone() }));
    }
    out
}

/// Reads a picture the way it is meant to be seen: cameras note how they were held.
pub fn decode(data: &[u8]) -> Result<RgbaImage, String> {
    use image::ImageDecoder as _;
    let bad = |e: image::ImageError| format!("Das Bild lässt sich nicht öffnen ({e}).");
    let mut d = image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format().map_err(|e| e.to_string())?.into_decoder().map_err(bad)?;
    let turned = d.orientation().map_err(bad)?;
    let mut i = image::DynamicImage::from_decoder(d).map_err(bad)?;
    i.apply_orientation(turned);
    Ok(i.into_rgba8())
}

fn prepare(full: &RgbaImage, cut: &Cut) -> Arc<RenderImage> {
    use image::imageops;
    let (w, h) = if cut.turns % 2 == 0 { (cut.width, cut.height) } else { (cut.height, cut.width) };
    let small = if (w, h) == full.dimensions() { full.clone() } else { imageops::resize(full, w.max(1), h.max(1), if w < full.width() { imageops::FilterType::CatmullRom } else { imageops::FilterType::Triangle }) };
    let mut turned = match cut.turns % 4 {
        0 => small,
        1 => imageops::rotate90(&small),
        2 => imageops::rotate180(&small),
        _ => imageops::rotate270(&small),
    };
    // the kit draws BGRA
    turned.pixels_mut().for_each(|p| p.0.swap(0, 2));
    Arc::new(RenderImage::new(vec![image::Frame::new(turned)]))
}

impl Viewer {
    pub fn new(client: Arc<Client>) -> Self {
        Self { client, receipt: String::new(), pages: vec![], at: 0, full: None, lines: None, problem: None, turns: 0, zoom: None, offset: point(0., 0.), area: size(0., 0.), scale: 1., shown: None, making: None, drag: None }
    }

    /// Shows the files of a receipt; stays where it is when they are the same as before.
    pub fn show(&mut self, receipt: &str, files: &[FileRef], cx: &mut Context<Self>) {
        let pages = pages_of(files);
        if self.receipt == receipt && self.pages == pages {
            return;
        }
        let same = self.receipt == receipt;
        self.receipt = receipt.into();
        self.pages = pages;
        self.go(if same { self.at.min(self.pages.len().saturating_sub(1)) } else { 0 }, cx);
    }

    pub fn page(&self) -> Option<&PageRef> {
        self.pages.get(self.at)
    }

    pub fn go(&mut self, to: usize, cx: &mut Context<Self>) {
        self.at = to.min(self.pages.len().saturating_sub(1));
        (self.turns, self.zoom, self.offset, self.problem) = (0, None, point(0., 0.), None);
        self.load(cx);
        cx.notify();
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.page().and_then(|p| p.invoice.clone()) {
            return self.load_invoice(id, cx);
        }
        let Some(id) = self.page().and_then(|p| p.picture.clone()) else { return };
        if self.full.as_ref().is_some_and(|(f, _)| *f == id) {
            return;
        }
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let found = match client.file(&id).await {
                Ok(path) => cx.background_spawn(async move { std::fs::read(path).map_err(|e| e.to_string()).and_then(|d| decode(&d)) }).await,
                Err(e) => Err(e.to_string()),
            };
            this.update(cx, |v, cx| {
                // somebody may have gone on meanwhile
                if v.page().and_then(|p| p.picture.as_ref()) != Some(&id) {
                    return;
                }
                match found {
                    Ok(i) => v.full = Some((id, Arc::new(i))),
                    Err(e) => v.problem = Some(e),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn load_invoice(&mut self, id: String, cx: &mut Context<Self>) {
        if self.lines.as_ref().is_some_and(|(l, _)| *l == id) {
            return;
        }
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let found = match client.file(&id).await {
                Ok(path) => std::fs::read(path).ok().and_then(|d| invoice::values(&d)).ok_or("Die E-Rechnung lässt sich nicht lesen.".to_string()),
                Err(e) => Err(e.to_string()),
            };
            this.update(cx, |v, cx| {
                if v.page().and_then(|p| p.invoice.as_ref()) == Some(&id) {
                    match found {
                        Ok(l) => v.lines = Some((id, l)),
                        Err(e) => v.problem = Some(e),
                    }
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub fn turn(&mut self, cx: &mut Context<Self>) {
        self.turns = (self.turns + 1) % 4;
        self.offset = point(0., 0.);
        cx.notify();
    }

    pub fn fit(&mut self, cx: &mut Context<Self>) {
        (self.zoom, self.offset) = (None, point(0., 0.));
        cx.notify();
    }

    pub fn is_fit(&self) -> bool {
        self.zoom.is_none()
    }

    /// Of the picture as it is turned.
    fn natural(&self) -> Option<(f32, f32)> {
        let (w, h) = self.full.as_ref()?.1.dimensions();
        Some(if self.turns % 2 == 0 { (w as f32, h as f32) } else { (h as f32, w as f32) })
    }

    fn fitting(&self) -> f32 {
        let Some((w, h)) = self.natural() else { return 1. };
        let room = |a: f32| (a - 2. * EDGE).max(40.);
        (room(self.area.width) / w).min(room(self.area.height) / h).min(2.)
    }

    /// `around`: this point of the pane, from its middle, stays where it is.
    pub fn zoom_by(&mut self, factor: f32, around: Point<f32>, cx: &mut Context<Self>) {
        let (old, fit) = (self.zoom.unwrap_or(self.fitting()), self.fitting());
        let new = (old * factor).clamp(fit.min(1.) * 0.5, MAX_ZOOM);
        let k = new / old;
        self.offset = point(around.x - (around.x - self.offset.x) * k, around.y - (around.y - self.offset.y) * k);
        self.zoom = Some(new);
        self.hold();
        cx.notify();
    }

    /// Keeps the picture in sight: one that fits stays in the middle.
    fn hold(&mut self) {
        let Some((w, h)) = self.natural() else { return };
        let z = self.zoom.unwrap_or(self.fitting());
        let most = |p: f32, a: f32| ((p * z + 2. * EDGE - a) / 2.).max(0.);
        let (x, y) = (most(w, self.area.width), most(h, self.area.height));
        self.offset = point(self.offset.x.clamp(-x, x), self.offset.y.clamp(-y, y));
    }

    /// Works out where the picture goes and gets it in the right size. Until that is there, the last one is stretched.
    fn lay_out(&mut self, bounds: Bounds<Pixels>, scale: f32, cx: &mut Context<Self>) -> Option<(Bounds<Pixels>, Arc<RenderImage>)> {
        self.area = size(f32::from(bounds.size.width), f32::from(bounds.size.height));
        self.scale = scale;
        self.hold();
        let id = self.page()?.picture.clone()?;
        let (w, h) = self.natural()?;
        let full = self.full.as_ref().filter(|(f, _)| *f == id)?.1.clone();
        let z = self.zoom.unwrap_or(self.fitting());
        let (w, h) = (w * z, h * z);
        // a picture drawn larger than it is gains nothing from being made larger first
        let k = (z * scale).min(1.);
        let (nw, nh) = self.natural()?;
        let device = |x: f32| ((x * k).round() as u32).clamp(1, LARGEST);
        let want = Cut { page: id, turns: self.turns, width: device(nw), height: device(nh) };
        if self.shown.as_ref().is_none_or(|(c, _)| *c != want) && self.making.as_ref() != Some(&want) {
            self.making = Some(want.clone());
            cx.spawn(async move |this, cx| {
                let (cut, picture) = cx.background_spawn(async move { (want.clone(), prepare(&full, &want)) }).await;
                this.update(cx, |v, cx| {
                    if v.making.as_ref() == Some(&cut) {
                        v.making = None;
                        if let Some((_, old)) = v.shown.replace((cut, picture)) {
                            cx.drop_image(old, None);
                        }
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
        let (cut, picture) = self.shown.as_ref()?;
        if cut.page != self.page()?.picture.clone()? || cut.turns != self.turns {
            return None;
        }
        let middle = bounds.center() + point(px(self.offset.x), px(self.offset.y));
        Some((Bounds::centered_at(middle, size(px(w), px(h))), picture.clone()))
    }

    fn off_middle(&self, at: Point<Pixels>, area: Bounds<Pixels>) -> Point<f32> {
        let d = at - area.center();
        point(d.x.into(), d.y.into())
    }
}

impl Render for Viewer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.look().clone();
        let note = |text: String| div().absolute().inset_0().flex().items_center().justify_center().px(px(EDGE * 2.)).text_color(t.muted).body().child(text);
        let empty = match self.page() {
            None => Some("Ohne Beleg erfasst".to_string()),
            Some(p) if p.picture.is_none() && p.invoice.is_none() => Some(p.name.clone()),
            _ => self.problem.clone(),
        };
        let me = cx.entity();
        let (line, grabbing) = (t.line_strong, self.drag.is_some());
        let area = std::rc::Rc::new(std::cell::Cell::new(Bounds::<Pixels>::default()));
        let (area_w, area_c) = (area.clone(), area.clone());
        div()
            .id("picture")
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(t.canvas)
            .when(self.zoom.is_some(), |d| if grabbing { d.cursor_grabbing() } else { d.cursor_grab() })
            .child(
                canvas(
                    move |bounds, window, cx| {
                        area.set(bounds);
                        me.update(cx, |v, cx| v.lay_out(bounds, window.scale_factor(), cx))
                    },
                    move |_, found, window, _| {
                        if let Some((at, picture)) = found {
                            window.paint_quad(quad(at.dilate(px(1.)), px(2.), line, px(0.), line, BorderStyle::Solid));
                            window.paint_image(at, at, Corners::all(px(1.)), picture, 0, false).ok();
                        }
                    },
                )
                .absolute()
                .size_full(),
            )
            .when_some(empty, |d, e| d.child(note(e)))
            .when_some(self.page().and_then(|p| p.invoice.as_ref()).and_then(|id| self.lines.as_ref().filter(|(l, _)| l == id)), |d, (_, lines)| d.child(paper(lines, &t)))
            .on_scroll(cx.listener(move |v, e: &ScrollEvent, window, cx| {
                let d = e.delta.pixel_delta(window.line_height());
                if e.modifiers.control || e.modifiers.platform || v.zoom.is_none() && !e.delta.precise() {
                    let around = v.off_middle(e.position, area_w.get());
                    v.zoom_by((f32::from(d.y) * 0.006).exp(), around, cx);
                } else if v.zoom.is_some() {
                    v.offset = point(v.offset.x + f32::from(d.x), v.offset.y + f32::from(d.y));
                    v.hold();
                    cx.notify();
                }
                cx.stop_propagation();
            }))
            .on_pinch({
                let area = area_c.clone();
                cx.listener(move |v, e: &PinchEvent, _, cx| {
                    let around = v.off_middle(e.position, area.get());
                    v.zoom_by(1. + e.delta, around, cx);
                })
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                    if e.click_count == 2 {
                        if v.zoom.is_some() {
                            v.fit(cx);
                        } else {
                            let (around, fit) = (v.off_middle(e.position, area_c.get()), v.fitting());
                            v.zoom_by((1. / fit).max(2.), around, cx);
                        }
                    } else if v.zoom.is_some() {
                        v.drag = Some(e.position);
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(|v, e: &MouseMoveEvent, _, cx| {
                if let Some(from) = v.drag {
                    if e.pressed_button != Some(MouseButton::Left) {
                        v.drag = None;
                    } else {
                        let d = e.position - from;
                        v.offset = point(v.offset.x + f32::from(d.x), v.offset.y + f32::from(d.y));
                        v.drag = Some(e.position);
                        v.hold();
                    }
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|v, _, _, cx| {
                if v.drag.take().is_some() {
                    cx.notify();
                }
            }))
    }
}

/// An electronic invoice, set like a printed one.
fn paper(lines: &[Line], t: &crate::theme::Tokens) -> impl IntoElement + use<> {
    let rows = lines.iter().map(|l| match l {
        Line::Heading(h) => div().pt(px(18.)).pb(px(6.)).mb(px(6.)).border_b_1().border_color(t.line).strong().child(h.clone()),
        Line::Value { label, text } => div().flex().gap(px(12.)).py(px(3.)).child(div().w(px(90.)).flex_shrink_0().text_color(t.muted).child(*label)).child(div().flex_1().min_w_0().digits().child(text.clone())),
        Line::Item { text, amount } => div().flex().gap(px(16.)).py(px(3.)).child(div().flex_1().min_w_0().child(text.clone())).child(div().flex_shrink_0().digits().child(amount.clone())),
    });
    div().id("invoice").absolute().inset_0().overflow_y_scroll().p(px(EDGE)).flex().flex_col().items_center().child(div().w_full().max_w(px(560.)).flex_shrink_0().p(px(28.)).bg(t.surface).border_1().border_color(t.line).rounded(px(2.)).body().text_color(t.ink).children(rows.collect::<Vec<_>>()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use groschen_model::Page;

    #[::core::prelude::v1::test]
    fn every_file_has_a_place_even_without_a_picture() {
        let f = |name: &str, kind: &str, pages: &[&str]| FileRef { id: name.into(), name: name.into(), kind: kind.into(), pages: pages.iter().map(|p| Page { id: (*p).into(), size: 1 }).collect(), ..Default::default() };
        let p = pages_of(&[f("a.jpg", "image/jpeg", &[]), f("b.pdf", "application/pdf", &["1", "2"]), f("c.xml", "text/xml", &[])]);
        assert_eq!(p.iter().map(|p| (p.file, p.picture.as_deref())).collect::<Vec<_>>(), [(0, Some("a.jpg")), (1, Some("1")), (1, Some("2")), (2, None)]);
    }

    #[::core::prelude::v1::test]
    fn pictures_are_cut_and_turned() {
        let mut i = RgbaImage::new(40, 20);
        i.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
        let p = prepare(&i, &Cut { page: String::new(), turns: 1, width: 20, height: 40 });
        assert_eq!((p.size(0).width.0, p.size(0).height.0), (20, 40));
        // the red corner has gone from top left to top right, as BGRA
        assert_eq!(&p.as_bytes(0).unwrap()[19 * 4..20 * 4], [0, 0, 255, 255]);
        assert!(decode(b"no picture").is_err());
    }
}
