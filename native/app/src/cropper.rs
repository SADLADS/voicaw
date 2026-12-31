//! Cutting a picture out before it's used as somebody's or something's own (`ImageCropper.jsx`): it's dragged behind a round
//! frame, and made larger.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Bounds, Context, CursorStyle, DismissEvent, DispatchPhase, Div, EventEmitter,
    FocusHandle, Focusable, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ObjectFit, PinchEvent, Pixels, Point, Render, RenderImage, Role, ScrollEvent,
    ScrollHandle, SharedString, Stateful, Task, Window, canvas, div, img, prelude::*, px, rgba,
};
use image::{RgbaImage, imageops};
use voicaw_client::attachment::kind_of;
use voicaw_client::crop::{Crop, MIDDLE, MOST_ZOOM};
use voicaw_client::theme::RADIUS_MD;

use crate::assets::icon;
use crate::attaching::smaller_with_holes;
use crate::button::{Button, Kind, own_focus, ring};
use crate::dialog::{self, Dialog, actions, body};
use crate::form_dialog::hint;
use crate::look::Looks;
use crate::named::Named;
use crate::pictures::still;
use crate::scroll::LINE;
use crate::slider::Slider;
use crate::ui::{TEXT, colour, icon, image, placed, trouble, turned};

/// The largest file that can be picked.
const LARGEST: u64 = 8 * 1024 * 1024;
/// The frame's side.
const FRAME: f32 = 300.;
/// How far from the frame's edge its corners are, for what's dark round the circle.
const CORNER: f32 = 64.;
/// Across, of what's cut out, at the most.
const CUT: u32 = 256;

/// What was cut out.
#[derive(Clone)]
pub struct Cut {
    /// As a WebP file.
    pub file: Vec<u8>,
    pub picture: Arc<RenderImage>,
    /// All of it if it's a GIF, which may move, and which part was cut out.
    pub gif: Option<(Arc<Vec<u8>>, [f32; 4])>,
}

impl EventEmitter<Cut> for Cropper {}
impl EventEmitter<DismissEvent> for Cropper {}

pub struct Cropper {
    state: State,
    crop: Crop,
    /// The file, if it's one.
    gif: Option<Arc<Vec<u8>>>,
    /// Where the pointer was last, while the picture's dragged.
    held: Option<Point<Pixels>>,
    /// Where the frame is.
    frame: Rc<Cell<Bounds<Pixels>>>,
    working: Option<Task<()>>,
    scroll: ScrollHandle,
    focus: FocusHandle,
}

enum State {
    Opening,
    Open {
        picture: Arc<RgbaImage>,
        /// It in some sizes, the smallest first, with its shorter side: nothing's drawn much smaller than it is.
        drawn: Vec<(f32, Arc<RenderImage>)>,
    },
    Failed,
}

impl Focusable for Cropper {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// What's said of a file that isn't a picture, and of one that's too large.
pub type Wrong = [&'static str; 2];

/// Asks for a picture, says what's wrong with it if it can't be used, and otherwise has it cut out.
pub fn pick_picture(
    wrong: Wrong,
    said: impl Fn(Option<SharedString>, &mut App) + 'static,
    cut: impl Fn(&Cut, &mut App) + 'static,
    window: &Window,
    cx: &mut App,
) {
    let picked = crate::file_dialog::which(false, cx);
    window
        .spawn(cx, async move |cx| {
            let paths = match picked.await {
                Ok(Ok(Some(paths))) => paths,
                Ok(Ok(None)) | Err(_) => return,
                // There's nothing that asks.
                Ok(Err(_)) => {
                    let _ = cx.update(|_, cx| said(Some(cx.t("media.upload.failed")), cx));
                    return;
                }
            };
            let Some(path) = paths.into_iter().next() else { return };
            let read = cx.background_spawn(async move { read(path, wrong) }).await;
            // Fails when the window's closed.
            let _ = cx.update(|window, cx| match read {
                Ok(file) => {
                    said(None, cx);
                    show(file, cut, window, cx);
                }
                Err(why) => said(Some(cx.t(why)), cx),
            });
        })
        .detach();
}

fn read(path: PathBuf, [no_picture, too_large]: Wrong) -> Result<Vec<u8>, &'static str> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    if !kind_of(&name).starts_with("image/") {
        return Err(no_picture);
    }
    let unread = |_| "media.cropper.loadFailed";
    if std::fs::metadata(&path).map_err(unread)?.len() > LARGEST {
        return Err(too_large);
    }
    std::fs::read(&path).map_err(unread)
}

fn show(file: Vec<u8>, cut: impl Fn(&Cut, &mut App) + 'static, window: &mut Window, cx: &mut App) {
    let density = window.scale_factor();
    let cropper = cx.new(|cx| Cropper::new(file, density, cx));
    cx.subscribe(&cropper, move |_, it: &Cut, cx| cut(it, cx)).detach();
    let title = cx.t("media.cropper.title");
    let dialog = cx.new(|cx| Dialog::new(title, cropper, cx));
    dialog::open(dialog, window, cx);
}

/// `picture`, for the screen, as large as the frame can want it, half that and so on.
fn sizes(picture: &RgbaImage, density: f32) -> Vec<(f32, Arc<RenderImage>)> {
    let (width, height) = picture.dimensions();
    let shorter = width.min(height);
    let mut sides = vec![];
    let mut side = FRAME * density;
    while side < shorter as f32 && side < FRAME * density * MOST_ZOOM {
        sides.push(side);
        side *= 2.;
    }
    // The last isn't larger than it is itself.
    sides.push(side.min(shorter as f32));
    let drawn = sides.into_iter().filter_map(|side| {
        let across = |all: u32| ((all as f32 * side / shorter as f32).round() as u32).max(1);
        let size = (across(width), across(height));
        let picture = match size == (width, height) {
            true => picture.clone(),
            false => smaller_with_holes(picture.clone(), size),
        };
        Some((side, image(turned(picture).into_raw(), size.0, size.1)?))
    });
    drawn.collect()
}

fn cut_out(picture: &RgbaImage, crop: &Crop) -> Option<Cut> {
    let (width, height) = picture.dimensions();
    let shorter = width.min(height);
    let [left, top, side] = crop.cut(shorter as f32).map(|it| it.round().max(0.) as u32);
    let side = side.clamp(1, shorter);
    let (left, top) = (left.min(width - side), top.min(height - side));
    let cut = imageops::crop_imm(picture, left, top, side, side).to_image();
    let to = side.min(CUT);
    let cut = if to < side { smaller_with_holes(cut, (to, to)) } else { cut };
    let file = webp::Encoder::from_rgba(&cut, to, to).encode_simple(false, 90.).ok()?.to_vec();
    Some(Cut { file, picture: image(turned(cut).into_raw(), to, to)?, gif: None })
}

impl Cropper {
    fn new(file: Vec<u8>, density: f32, cx: &mut Context<Self>) -> Self {
        let file = Arc::new(file);
        let gif = file.starts_with(b"GIF8").then(|| file.clone());
        let opening = cx.background_spawn(async move {
            let picture = still(&file)?;
            let drawn = sizes(&picture, density);
            (!drawn.is_empty()).then(|| (Arc::new(picture), drawn))
        });
        cx.on_release(|this, cx| {
            if let State::Open { drawn, .. } = &mut this.state {
                drawn.drain(..).for_each(|(_, image)| cx.drop_image(image, None));
            }
        })
        .detach();
        let working = cx.spawn(async move |this, cx| {
            let opened = opening.await;
            // It may have been closed meanwhile.
            let _ = this.update(cx, |this: &mut Self, cx| {
                this.working = None;
                this.state = match opened {
                    Some((picture, drawn)) => {
                        let (width, height) = picture.dimensions();
                        this.crop = Crop::new(width as f32, height as f32);
                        State::Open { picture, drawn }
                    }
                    None => State::Failed,
                };
                cx.notify();
            });
        });
        Self {
            state: State::Opening,
            crop: Crop::new(1., 1.),
            gif,
            held: None,
            frame: Rc::default(),
            working: Some(working),
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
        }
    }

    fn is_open(&self) -> bool {
        matches!(self.state, State::Open { .. })
    }

    fn apply(&mut self, cx: &mut Context<Self>) {
        let State::Open { picture, .. } = &self.state else { return };
        if self.working.is_some() {
            return;
        }
        let (picture, crop) = (picture.clone(), self.crop);
        let gif = self.gif.clone().map(|gif| (gif, crop.part()));
        let cutting = cx.background_spawn(async move { cut_out(&picture, &crop) });
        self.working = Some(cx.spawn(async move |this, cx| {
            let cut = cutting.await;
            let _ = this.update(cx, |this, cx| {
                this.working = None;
                match cut {
                    Some(cut) => {
                        cx.emit(Cut { gif, ..cut });
                        cx.emit(DismissEvent);
                    }
                    None => this.state = State::Failed,
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn change(&mut self, change: impl FnOnce(&mut Crop), cx: &mut Context<Self>) {
        if self.is_open() {
            change(&mut self.crop);
            cx.notify();
        }
    }

    fn zoom_by(&mut self, by: f32, around: (f32, f32), cx: &mut Context<Self>) {
        self.change(|crop| crop.set_zoom(crop.zoom() * by, around), cx);
    }

    /// Where that is in the frame.
    fn inside(&self, at: Point<Pixels>) -> (f32, f32) {
        let from = self.frame.get().origin;
        (f32::from(at.x - from.x) / FRAME, f32::from(at.y - from.y) / FRAME)
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let step = if event.keystroke.modifiers.shift { 0.1 } else { 0.02 };
        let (across, down) = match event.keystroke.key.as_str() {
            "left" => (step, 0.),
            "right" => (-step, 0.),
            "up" => (0., step),
            "down" => (0., -step),
            key => {
                let typed = event.keystroke.key_char.as_deref().unwrap_or(key);
                let by = match typed {
                    "+" | "=" => 1.1,
                    "-" => 1. / 1.1,
                    _ => return,
                };
                cx.stop_propagation();
                return self.zoom_by(by, MIDDLE, cx);
            }
        };
        cx.stop_propagation();
        self.change(|crop| crop.move_by(across, down), cx);
    }

    /// It follows the pointer out of the frame, too.
    fn drags(&self, cx: &mut Context<Self>) -> impl IntoElement + Styled + use<> {
        let (this, is_held) = (cx.entity(), self.held.is_some());
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
            move |_, hitbox, window, _| {
                let cursor = if is_held { CursorStyle::ClosedHand } else { CursorStyle::OpenHand };
                window.set_cursor_style(cursor, &hitbox);
                let dragged = this.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase != DispatchPhase::Capture || dragged.read(cx).held.is_none() {
                        return;
                    }
                    dragged.update(cx, |this, cx| {
                        let Some(from) = this.held.replace(event.position) else { return };
                        let by = event.position - from;
                        let by = (f32::from(by.x) / FRAME, f32::from(by.y) / FRAME);
                        this.change(|crop| crop.move_by(by.0, by.1), cx);
                    });
                });
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture && this.read(cx).held.is_some() {
                        this.update(cx, |this, cx| {
                            this.held = None;
                            cx.notify();
                        });
                    }
                });
            },
        )
    }

    fn picture(&self, window: &Window) -> Option<impl IntoElement + use<>> {
        let State::Open { drawn, .. } = &self.state else { return None };
        let wanted = FRAME * window.scale_factor() * self.crop.zoom();
        let (_, image) = drawn.iter().find(|(side, _)| *side >= wanted).or(drawn.last())?;
        let [left, top, width, height] = self.crop.place().map(|it| px(it * FRAME));
        let image = img(image.clone()).object_fit(ObjectFit::Fill);
        let place = div().absolute().left(left).top(top).w(width).h(height);
        Some(place.child(div().size_full().child(image.size_full()).named("crop-picture")))
    }

    fn framed(&self, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let colours = cx.colours();
        let out = |by: f32| div().absolute().inset(px(-by)).border(px(by));
        let dark = out(CORNER).rounded_full().border_color(rgba(0x0000_0099));
        let circle = div().absolute().inset_0().rounded_full().border_2();
        // Nothing's cut off along round corners, so they're painted over.
        let corners = out(RADIUS_MD).rounded(px(RADIUS_MD * 2.));
        let inside = div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            .rounded(px(RADIUS_MD))
            .bg(colour(colours.bg_base))
            .children(self.picture(window))
            .child(dark)
            .child(circle.border_color(colour(colours.on_accent)))
            .child(corners.border_color(colour(colours.bg_elevated)));
        let focus = self.focus.clone().tab_stop(true);
        div()
            .id("crop-frame")
            .named("crop-frame")
            .role(Role::Group)
            .aria_label(cx.t("media.cropper.frame"))
            .track_focus(&focus)
            .relative()
            .size(px(FRAME))
            .mt(px(8.))
            .mx_auto()
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    this.held = Some(event.position);
                    cx.notify();
                }),
            )
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                cx.stop_propagation();
                // Up makes it larger.
                let by = f32::from(event.delta.pixel_delta(LINE).y);
                let around = this.inside(event.position);
                this.zoom_by((by * 0.002).exp(), around, cx);
            }))
            .on_pinch(cx.listener(|this, event: &PinchEvent, _, cx| {
                cx.stop_propagation();
                let around = this.inside(event.position);
                this.zoom_by(1. + event.delta, around, cx);
            }))
            .child(inside)
            .child(placed(&self.frame))
            .child(self.drags(cx).absolute().inset_0())
            .children(ring(&focus, RADIUS_MD, 0., window, cx))
    }

    fn step(
        &self,
        id: &'static str,
        (key, path, by): (&'static str, &'static str, f32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let colours = cx.colours();
        let focus = own_focus(id.into(), window, cx).tab_stop(self.is_open());
        let (front, behind) = (colour(colours.fg), colour(colours.bg_hover));
        let sign = icon(path).size(px(20.)).text_color(colour(colours.fg_muted));
        div()
            .id(id)
            .named(id)
            .group(id)
            .role(Role::Button)
            .aria_label(cx.t(key))
            .track_focus(&focus)
            .relative()
            .flex_none()
            .size(px(28.))
            .rounded(px(6.))
            .flex()
            .items_center()
            .justify_center()
            .when(self.is_open(), |it| {
                it.cursor_pointer()
                    .hover(move |it| it.bg(behind))
                    .on_click(cx.listener(move |this, _, _, cx| this.zoom_by(by, MIDDLE, cx)))
            })
            .child(sign.group_hover(id, move |it| it.text_color(front)))
            .children(ring(&focus, 6., 0., window, cx))
    }

    fn parts(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if let State::Failed = self.state {
            return vec![trouble(cx.t("media.cropper.loadFailed"), cx).into_any_element()];
        }
        let less = ("media.cropper.zoomOut", icon::MINUS, 1. / 1.25);
        let more = ("media.cropper.zoomIn", icon::PLUS, 1.25);
        let this = cx.entity();
        let slider = Slider::new(
            "zoom",
            cx.t("media.cropper.zoom"),
            1. ..=MOST_ZOOM,
            0.01,
            self.crop.zoom(),
            move |zoom, _, cx| {
                this.update(cx, |this, cx| this.change(|crop| crop.set_zoom(zoom, MIDDLE), cx));
            },
        );
        let zoom = div()
            .w(px(FRAME))
            .mt(px(12.))
            .mx_auto()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(self.step("zoom-out", less, window, cx))
            .child(slider)
            .child(self.step("zoom-in", more, window, cx));
        let says = div().text_center().child(hint(cx.t("media.cropper.hint"), cx));
        vec![
            self.framed(window, cx).into_any_element(),
            zoom.into_any_element(),
            says.into_any_element(),
        ]
    }
}

impl Render for Cropper {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let cancel = Button::new("cancel", cx.t("common.cancel"))
            .kind(Kind::Secondary)
            .called("cancel-crop")
            .on_press(cx.listener(|_, _, _, cx| cx.emit(DismissEvent)));
        let apply = Button::new("apply", cx.t("media.cropper.apply"))
            .called("apply-crop")
            .disabled(!self.is_open() || self.working.is_some())
            .on_press(cx.listener(|this, _, _, cx| this.apply(cx)));
        let parts = self.parts(window, cx);
        div()
            .min_h_0()
            .flex()
            .flex_col()
            .text_size(px(TEXT))
            .line_height(px(TEXT * 1.5))
            .child(body(&self.scroll, parts, window, cx))
            .child(actions(cx).child(cancel).child(apply))
    }
}
