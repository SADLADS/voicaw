//! Selected text that's dragged to another place in its box, or copied there with Ctrl, as browsers do.

use gpui::{Bounds, Context, CursorStyle, MouseMoveEvent, MouseUpEvent, Pixels, Point, Window, px};
use voicaw_client::editor::Selection;

use super::MessageBox;
use crate::rich_text::Spot;

/// The mouse moves this far before it's no click any more.
const MOVES: Pixels = px(4.);

pub(super) struct Dragging {
    from: Point<Pixels>,
    has_moved: bool,
    /// Where it would go: nowhere outside the box.
    to: Option<(usize, bool)>,
    copies: bool,
}

impl Dragging {
    pub fn new(from: Point<Pixels>) -> Self {
        Self { from, has_moved: false, to: None, copies: false }
    }
}

impl MessageBox {
    /// Whether `position` is on what's selected, and that can be dragged.
    pub(super) fn is_selected(&self, position: Point<Pixels>) -> bool {
        let selected = self.editor.selection().range();
        !self.is_secret() && self.character_under(position).is_some_and(|at| selected.contains(&at))
    }

    pub(super) fn mouse_style(&self) -> CursorStyle {
        match &self.dragging {
            Some(Dragging { has_moved: true, copies: true, .. }) => CursorStyle::DragCopy,
            Some(Dragging { has_moved: true, .. }) => CursorStyle::Arrow,
            _ => CursorStyle::IBeam,
        }
    }

    pub(super) fn text_dragged(
        &mut self,
        event: &MouseMoveEvent,
        bounds: Bounds<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let to = bounds.contains(&event.position).then(|| self.place_at(event.position));
        let Some(dragging) = &mut self.dragging else { return };
        dragging.has_moved |= (event.position - dragging.from).magnitude() >= f64::from(MOVES);
        if dragging.has_moved {
            dragging.to = to;
            dragging.copies = event.modifiers.control;
            cx.notify();
        }
    }

    /// The line it would go to, and where in that line.
    pub(super) fn dropping_at(&self) -> Option<(usize, Spot)> {
        let (at, at_row_end) = self.dragging.as_ref()?.to?;
        let at = self.seen_place(at);
        let line = self.line_of(at);
        Some((line, Spot { at: at - self.lines[line].range.start, at_row_end }))
    }

    pub(super) fn text_dropped(
        &mut self,
        event: &MouseUpEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(dragging) = self.dragging.take() else { return };
        cx.notify();
        if !dragging.has_moved {
            // Only a click after all.
            let on = self.character_under(dragging.from).and_then(|at| self.object_at(at));
            let Some(on) = on else {
                return self.move_to(self.place_at(dragging.from), false, window, cx);
            };
            self.editor.select(Selection { anchor: on.start, head: on.end });
            self.changed(false, window, cx);
        } else if let Some((at, _)) = dragging.to {
            self.editor.drag_to(at, event.modifiers.control);
            self.changed(true, window, cx);
            self.keep_selected(cx);
        }
    }
}
