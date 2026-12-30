//! Somebody's camera or screen where it's shown, drawn anew with each picture that comes. A camera only comes while
//! something shows it (`showCamera` in `voiceClient.js`).

use std::sync::Arc;

use gpui::{
    App, Bounds, Context, Corners, Entity, Pixels, Render, RenderImage, Task, Window, canvas,
    point, prelude::*, px, size,
};
use voicaw_call::{Space, What};
use voicaw_client::zoom::{Screen, View};

use super::Calling;
use super::sight::{Seen, Sight};

pub struct Show {
    calling: Entity<Calling>,
    who: String,
    what: What,
    /// Nothing's left empty beside it, and what doesn't fit is cut off.
    is_filled: bool,
    corners: Corners<Pixels>,
    view: View,
    sight: Option<Sight>,
    drawn: Option<Seen>,
    _comes: Option<Task<()>>,
}

impl Show {
    pub fn new(
        calling: Entity<Calling>,
        (who, what): (String, What),
        is_filled: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&calling, |this, _, cx| this.find(cx)).detach();
        let by = cx.entity_id();
        cx.on_release(move |this, cx| {
            this.let_go(None, cx);
            if this.what == What::Camera {
                this.calling.clone().update(cx, |calling, cx| calling.camera_gone(by, cx));
            }
        })
        .detach();
        let mut this = Self {
            calling,
            who,
            what,
            is_filled,
            corners: Corners::default(),
            view: Screen::WHOLE,
            sight: None,
            drawn: None,
            _comes: None,
        };
        this.find(cx);
        this
    }

    pub fn set_corners(&mut self, corners: Corners<Pixels>) {
        self.corners = corners;
    }

    /// How it lies in its place.
    pub fn look(&mut self, view: View) {
        self.view = view;
    }

    /// How large its pictures come. None before the first.
    pub fn natural(&self) -> Option<(u32, u32)> {
        let last = self.sight.as_ref().and_then(Sight::seen);
        last.as_ref().or(self.drawn.as_ref()).map(|it| it.natural)
    }

    fn find(&mut self, cx: &mut Context<Self>) {
        let now = self.calling.read(cx).now();
        let sight = now
            .and_then(|now| now.sights.into_iter().rev().find(|it| it.is_of(&self.who, self.what)));
        // The last of one that's gone is still shown until there's another.
        let Some(sight) = sight.filter(|it| self.sight.as_ref() != Some(it)) else { return };
        let mut comes = sight.comes();
        self.sight = Some(sight);
        self._comes = Some(cx.spawn(async move |this, cx| {
            while comes.changed().await.is_ok() {
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    return;
                }
            }
        }));
        cx.notify();
    }

    /// Of the last picture: it would stay in the graphics card for a while, and there are many.
    fn let_go(&mut self, window: Option<&mut Window>, cx: &mut App) {
        let Some(old) = self.drawn.take() else { return };
        let is_last = self.sight.as_ref().and_then(Sight::seen);
        let is_last = is_last.is_some_and(|it| Arc::ptr_eq(&it.image, &old.image));
        // Something else shows it too: then it's for that to do.
        if Arc::strong_count(&old.image) <= 1 + usize::from(is_last) {
            cx.drop_image(old.image, window);
        }
    }

    fn take(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(seen) = self.sight.as_ref().and_then(Sight::seen) else { return };
        if self.drawn.as_ref().is_some_and(|it| Arc::ptr_eq(&it.image, &seen.image)) {
            return;
        }
        self.let_go(Some(window), cx);
        self.drawn = Some(seen);
    }

    /// Tells how large it's to come.
    fn fit(&self, bounds: Bounds<Pixels>, by: gpui::EntityId, window: &Window, cx: &mut App) {
        let pixels = |length: Pixels, scale: f32| {
            (f32::from(length) * window.scale_factor() * scale).round().max(1.) as u32
        };
        let room = |scale| (pixels(bounds.size.width, scale), pixels(bounds.size.height, scale));
        let (width, height) = room(self.view.scale);
        if let Some(sight) = &self.sight {
            sight.fit(Space { width, height, is_filled: self.is_filled });
        }
        if self.what == What::Camera {
            let calling = self.calling.clone();
            // Not anew with every step it's zoomed by.
            calling.update(cx, |it, _| it.camera_shown(&self.who, by, room(1.)));
        }
    }

    fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window) {
        let Some(Seen { image, natural }) = &self.drawn else { return };
        let (across, down) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        let (width, height) = (natural.0 as f32, natural.1 as f32);
        let (wide, high) = (across / width, down / height);
        let scale = if self.is_filled { wide.max(high) } else { wide.min(high) };
        let scale = scale * self.view.scale;
        let density = window.scale_factor();
        let shown = size(px(width * scale), px(height * scale));
        let middle = bounds.center() + point(px(self.view.x), px(self.view.y));
        let whole = |at: Pixels| px((f32::from(at) * density).round() / density);
        let corner = (middle - point(shown.width / 2., shown.height / 2.)).map(whole);
        // As it was made, so sharp, but for part of a pixel.
        let made = image.size(0);
        let made = size(px(made.width.0 as f32 / density), px(made.height.0 as f32 / density));
        let is_made = (made.width - shown.width).abs() * density < px(2.)
            && (made.height - shown.height).abs() * density < px(2.);
        let place = Bounds::new(corner, if is_made { made } else { shown });
        Self::put(image, place, bounds, self.corners, window);
    }

    /// `room`: what's outside of it isn't seen. Its corners are round unless there's something beside the picture.
    fn put(
        image: &Arc<RenderImage>,
        place: Bounds<Pixels>,
        room: Bounds<Pixels>,
        corners: Corners<Pixels>,
        window: &mut Window,
    ) {
        // But for part of a pixel.
        let near =
            Bounds::new(place.origin - point(px(1.5), px(1.5)), place.size + size(px(3.), px(3.)));
        let is_filled = near.contains(&room.origin) && near.contains(&room.bottom_right());
        let corners = if is_filled { corners } else { Corners::default() };
        // Fails only when the graphics card has no room: the next one may fit.
        let _ = window.paint_image(room, place, corners, image.clone(), 0, false);
    }
}

impl Render for Show {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.take(window, cx);
        let (this, painted) = (cx.entity(), cx.entity());
        canvas(
            move |bounds, window, cx| {
                this.update(cx, |it, cx| it.fit(bounds, cx.entity_id(), window, cx));
            },
            move |bounds, (), window, cx| painted.read(cx).paint(bounds, window),
        )
        .size_full()
    }
}
