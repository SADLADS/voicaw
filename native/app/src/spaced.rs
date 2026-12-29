//! Words with room between their letters, as CSS's `letter-spacing`: the toolkit has none.

use gpui::{
    App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, LayoutId, Pixels,
    ShapedLine, SharedString, Style, TextAlign, Window, point, px,
};
use unicode_segmentation::UnicodeSegmentation;

pub struct Spaced {
    says: SharedString,
    /// After each letter.
    space: Pixels,
}

/// One line of it. In the font and colour around it.
pub fn spaced(says: impl Into<SharedString>, space: Pixels) -> Spaced {
    Spaced { says: says.into(), space }
}

impl Element for Spaced {
    /// Each letter and where it is, and how high the line is.
    type RequestLayoutState = (Vec<(Pixels, ShapedLine)>, Pixels);
    type PrepaintState = ();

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
    ) -> (LayoutId, Self::RequestLayoutState) {
        let look = window.text_style();
        let size = look.font_size.to_pixels(window.rem_size());
        let shape = |says: SharedString| {
            let run = look.to_run(says.len());
            window.text_system().shape_line(says, size, &[run], None)
        };
        // Where each is among the others: some stand closer together.
        let whole = shape(self.says.clone());
        let mut letters = Vec::new();
        let mut before = px(0.);
        for (index, letter) in self.says.grapheme_indices(true) {
            letters.push((whole.x_for_index(index) + before, shape(letter.to_owned().into())));
            before += self.space;
        }
        let high = window.line_height();
        let mut style = Style::default();
        style.size.width = (whole.width + before).into();
        style.size.height = high.into();
        style.flex_shrink = 0.;
        (window.request_layout(style, [], cx), (letters, high))
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (letters, high): &mut Self::RequestLayoutState,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        for (at, letter) in letters {
            let from = bounds.origin + point(*at, px(0.));
            // Fails only when the graphics card has no room for it.
            let _ = letter.paint(from, *high, TextAlign::Left, None, window, cx);
        }
    }
}
