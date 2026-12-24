//! What the message box's lines are in: it scrolls them, and takes the mouse and typed text.

use gpui::{
    AnyElement, App, Bounds, ContentMask, CursorStyle, DispatchPhase, Display, Edges, Element,
    ElementId, ElementInputHandler, Entity, GlobalElementId, Hitbox, HitboxBehavior,
    InspectorElementId, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Overflow, Pixels, ScrollEvent, Style, Window, point, px,
};

use super::{MAX_HEIGHT, MessageBox, look::LINE_HEIGHT};

pub struct Area {
    pub message_box: Entity<MessageBox>,
    pub lines: Vec<AnyElement>,
    pub placeholder: Option<AnyElement>,
}

/// The room around the lines.
const PADDING: Pixels = px(8.);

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
        let height = bottom.map_or(px(0.), |bottom| bottom + PADDING - bounds.top());
        let furthest = (height - bounds.size.height).max(px(0.));
        self.message_box.update(cx, |this, cx| {
            this.scrolled = this.scrolled.clamp(px(0.), furthest);
            if !std::mem::take(&mut this.reveal) {
                return;
            }
            let Some((line, cursor)) = this.cursor_in_line(cx) else { return };
            let Some(id) = lines.get(line) else { return };
            let top = window.layout_bounds(*id).top() - bounds.top() + cursor.top();
            let under = top + cursor.size.height + PADDING - bounds.size.height;
            let shows = this.scrolled.max(under).min(top - PADDING);
            this.scrolled = shows.clamp(px(0.), furthest);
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
        let mut style = Style {
            display: Display::Block,
            padding: Edges::all(PADDING.into()),
            overflow: point(Overflow::Hidden, Overflow::Hidden),
            ..Style::default()
        };
        style.max_size.height = MAX_HEIGHT.into();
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
        let up = point(px(0.), -self.message_box.read(cx).scrolled);
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            window.with_element_offset(up, |window| {
                for line in self.lines.iter_mut().chain(&mut self.placeholder) {
                    line.prepaint(window, cx);
                }
            });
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
        window.set_cursor_style(CursorStyle::IBeam, hitbox);
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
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
                    _ => {}
                });
            }
        });
        // Selecting goes on wherever the mouse goes. Always listening: a quick click ends before
        // the next frame.
        let this = self.message_box.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture && this.read(cx).selecting.is_some() {
                this.update(cx, |this, cx| this.mouse_dragged(event.position, window, cx));
            }
        });
        let this = self.message_box.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
            if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                this.update(cx, |this, _| this.selecting = None);
            }
        });
        let (this, area) = (self.message_box.clone(), hitbox.clone());
        window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble && area.should_handle_scroll(window) {
                let by = event.delta.pixel_delta(LINE_HEIGHT).y;
                this.update(cx, |this, cx| {
                    this.scrolled -= by;
                    cx.notify();
                });
            }
        });
    }
}
