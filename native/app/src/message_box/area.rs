//! What the message box's lines are in: it draws them as far down as they're scrolled, and takes the mouse and typed text.

use gpui::{
    AnyElement, App, Bounds, ContentMask, DispatchPhase, Display, Edges, Element, ElementId,
    ElementInputHandler, Entity, GlobalElementId, Hitbox, HitboxBehavior, InspectorElementId,
    LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Overflow, Pixels, Style,
    Window, point, px,
};

use super::{MAX_HEIGHT, MessageBox};
use crate::rich_text::Spot;
use crate::scroll::Reach;

pub struct Area {
    pub message_box: Entity<MessageBox>,
    pub lines: Vec<AnyElement>,
    pub placeholder: Option<AnyElement>,
}

impl Area {
    /// How far down it's scrolled, for the cursor to show if it should. The rows are worked out by
    /// now, but nothing is placed yet.
    fn scroll(
        &self,
        bounds: Bounds<Pixels>,
        lines: &[LayoutId],
        window: &mut Window,
        cx: &mut App,
    ) {
        let bottom = lines.last().map(|id| window.layout_bounds(*id).bottom());
        let padding = self.message_box.read(cx).padding;
        let height = bottom.map_or(px(0.), |bottom| bottom + padding.height - bounds.top());
        let furthest = (height - bounds.size.height).max(px(0.));
        self.message_box.update(cx, |this, cx| {
            let seen = bounds.size.height;
            this.place.set(Reach { furthest, seen, ..this.place.get() });
            if !std::mem::take(&mut this.reveal) {
                return;
            }
            let Some((line, cursor)) = this.cursor_in_line(cx) else { return };
            if this.is_one_line() {
                let end = Spot { at: this.lines[line].range.end, at_row_end: false };
                let long = this.lines[line].paragraph.cursor_inside(end, cx);
                // The cursor's part of it.
                let long = long.map_or(px(0.), |end| end.right());
                let seen = bounds.size.width - padding.width * 2.;
                let across = this.across.max(cursor.right() - seen).min(cursor.left());
                this.across = across.min(long - seen).max(px(0.));
                return;
            }
            let Some(id) = lines.get(line) else { return };
            let top = window.layout_bounds(*id).top() - bounds.top() + cursor.top();
            let under = top + cursor.size.height + padding.height - bounds.size.height;
            let at = this.place.get().at.max(under).min(top - padding.height);
            this.place.set(Reach { at, furthest, seen });
        });
    }
}

impl Element for Area {
    type RequestLayoutState = Vec<LayoutId>;
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Vec<LayoutId>) {
        let lines: Vec<_> =
            self.lines.iter_mut().map(|line| line.request_layout(window, cx)).collect();
        let placeholder = self.placeholder.as_mut().map(|one| one.request_layout(window, cx));
        let this = self.message_box.read(cx);
        let one_line = this.is_one_line().then(|| this.line_height + this.padding.height * 2.);
        let (padding, height) = (this.padding, this.height.or(one_line));
        let mut style = Style {
            display: Display::Block,
            padding: Edges {
                top: padding.height.into(),
                bottom: padding.height.into(),
                left: padding.width.into(),
                right: padding.width.into(),
            },
            overflow: point(Overflow::Hidden, Overflow::Hidden),
            ..Style::default()
        };
        match height {
            Some(height) => style.size.height = height.into(),
            None => style.max_size.height = MAX_HEIGHT.into(),
        }
        (window.request_layout(style, lines.iter().copied().chain(placeholder), cx), lines)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        lines: &mut Vec<LayoutId>,
        window: &mut Window,
        cx: &mut App,
    ) -> Hitbox {
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        self.scroll(bounds, lines, window, cx);
        let this = self.message_box.read(cx);
        let up = point(-this.across, -this.place.get().at);
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            window.with_element_offset(up, |window| {
                for line in &mut self.lines {
                    line.prepaint(window, cx);
                }
            });
            if let Some(placeholder) = &mut self.placeholder {
                placeholder.prepaint(window, cx);
            }
        });
        hitbox
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Vec<LayoutId>,
        hitbox: &mut Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus = self.message_box.read(cx).focus.clone();
        let input = ElementInputHandler::new(bounds, self.message_box.clone());
        window.handle_input(&focus, input, cx);
        window.set_cursor_style(self.message_box.read(cx).mouse_style(), hitbox);
        let this = self.message_box.read(cx);
        // One line ends where its room does.
        let room = if this.is_one_line() { this.padding.width } else { px(0.) };
        let mut seen = bounds;
        seen.origin.x += room;
        seen.size.width -= room * 2.;
        window.with_content_mask(Some(ContentMask { bounds: seen }), |window| {
            for line in self.lines.iter_mut().chain(&mut self.placeholder) {
                line.paint(window, cx);
            }
        });

        let (this, area) = (self.message_box.clone(), hitbox.clone());
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble && area.is_hovered(window) {
                this.update(cx, |this, cx| match event.button {
                    MouseButton::Left => this.mouse_down(event, window, cx),
                    MouseButton::Middle => this.paste_selected(event.position, window, cx),
                    MouseButton::Right => this.right_click(event, window, cx),
                    MouseButton::Navigate(_) => {}
                });
            }
        });
        // Selecting goes on wherever the mouse goes. Always listening: a quick click ends before
        // the next frame.
        let this = self.message_box.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            if phase != DispatchPhase::Capture {
                return;
            }
            if this.read(cx).selecting.is_some() {
                this.update(cx, |this, cx| this.mouse_dragged(event.position, window, cx));
            } else if this.read(cx).dragging.is_some() {
                this.update(cx, |this, cx| this.text_dragged(event, bounds, cx));
            }
        });
        let this = self.message_box.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                this.update(cx, |this, cx| {
                    this.selecting = None;
                    this.text_dropped(event, window, cx);
                });
            }
        });
    }
}
