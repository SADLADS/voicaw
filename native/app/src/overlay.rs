//! A window over a game: see-through, above everything, and clicks go through it to the game. Unlocked it's
//! another window, over the whole screen, which takes the mouse and the keyboard until it's gone.
//!
//! Wayland has a kind of window for this (GNOME hasn't: there's no overlay there), which its desktop places. On
//! X11 and Windows it's a popup that `voicaw_desktop::over` puts there.

use gpui::{
    AnyWindowHandle, App, Bounds, DisplayId, Entity, FocusHandle, Pixels, Render, Size, Task,
    WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, point, px,
};
use voicaw_desktop::over::{Over, Place, Touch};

use crate::shell::system_window;

const MARGIN: Pixels = px(16.);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Corner {
    #[default]
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Corner {
    fn is_right(self) -> bool {
        matches!(self, Self::TopRight | Self::BottomRight)
    }

    fn is_bottom(self) -> bool {
        matches!(self, Self::BottomLeft | Self::BottomRight)
    }

    fn of(self, screen: Bounds<Pixels>, size: Size<Pixels>) -> Bounds<Pixels> {
        let left = if self.is_right() {
            screen.right() - size.width - MARGIN
        } else {
            screen.left() + MARGIN
        };
        let top = if self.is_bottom() {
            screen.bottom() - size.height - MARGIN
        } else {
            screen.top() + MARGIN
        };
        Bounds::new(point(left, top), size)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shown {
    /// In a corner, for looking at.
    Locked(Corner, Size<Pixels>),
    /// Over the whole screen, for using.
    Unlocked,
}

/// The screen it goes on.
#[derive(Clone, Copy, Debug)]
pub struct Screen {
    pub id: Option<DisplayId>,
    pub bounds: Bounds<Pixels>,
}

pub struct Overlay {
    window: AnyWindowHandle,
    shown: Shown,
    screen: Bounds<Pixels>,
    /// None on Wayland.
    over: Option<Over>,
}

impl Overlay {
    pub fn open<V: Render>(
        page: Entity<V>,
        shown: Shown,
        screen: Screen,
        cx: &mut App,
    ) -> Task<anyhow::Result<Self>> {
        let on_wayland = cx.compositor_name() == "Wayland";
        let bounds = match shown {
            Shown::Locked(corner, size) => corner.of(screen.bounds, size),
            Shown::Unlocked => screen.bounds,
        };
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_background: WindowBackgroundAppearance::Transparent,
            kind: if on_wayland { on_its_layer(shown) } else { WindowKind::PopUp },
            display_id: screen.id,
            titlebar: None,
            // `Over` shows it, once clicks go through it.
            show: on_wayland,
            focus: false,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            // Who's talking shows while the game has the keyboard.
            inactive_frame_interval: None,
            ..Default::default()
        };
        let window = cx.open_window(options, |_, _| page);
        cx.spawn(async move |cx| {
            let window: AnyWindowHandle = window.await?.into();
            let over = window.update(cx, |_, window, _| {
                if on_wayland {
                    if shown != Shown::Unlocked {
                        window.set_input_region(Some(&[]));
                    }
                    return Ok(None);
                }
                let touch = if shown == Shown::Unlocked { Touch::Takes } else { Touch::Through };
                let place = pixels(bounds, window.scale_factor());
                let over =
                    system_window(window).map(|it| Over::show(it, touch, place)).transpose()?;
                std::io::Result::Ok(over)
            });
            match over {
                Ok(Ok(over)) => Ok(Self { window, shown, screen: screen.bounds, over }),
                // One that takes the clicks meant for the game is worse than none.
                Ok(Err(error)) => {
                    let _ = window.update(cx, |_, window, _| window.remove_window());
                    Err(error.into())
                }
                Err(closed) => Err(closed),
            }
        })
    }

    /// As big as what's in it now, in the same corner.
    pub fn set_size(&mut self, size: Size<Pixels>, cx: &mut App) {
        let Shown::Locked(corner, before) = self.shown else { return };
        if before == size {
            return;
        }
        self.shown = Shown::Locked(corner, size);
        let bounds = corner.of(self.screen, size);
        // Fails when it's just being closed.
        let _ = self.window.update(cx, |_, window, _| match &self.over {
            Some(over) => drop(over.place(pixels(bounds, window.scale_factor()))),
            None => window.resize(size),
        });
    }

    pub fn focus(&self, on: &FocusHandle, cx: &mut App) {
        let _ = self.window.update(cx, |_, window, cx| window.focus(on, cx));
    }

    pub fn close(self, cx: &mut App) {
        drop(self.over);
        let _ = self.window.update(cx, |_, window, _| window.remove_window());
    }
}

#[cfg(not(target_os = "linux"))]
fn on_its_layer(_: Shown) -> WindowKind {
    WindowKind::PopUp
}

#[cfg(target_os = "linux")]
fn on_its_layer(shown: Shown) -> WindowKind {
    use gpui::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
    let (anchor, margin, keyboard_interactivity) = match shown {
        Shown::Locked(corner, _) => {
            let across = if corner.is_right() { Anchor::RIGHT } else { Anchor::LEFT };
            let down = if corner.is_bottom() { Anchor::BOTTOM } else { Anchor::TOP };
            (across | down, MARGIN, KeyboardInteractivity::None)
        }
        Shown::Unlocked => (Anchor::all(), px(0.), KeyboardInteractivity::Exclusive),
    };
    WindowKind::LayerShell(LayerShellOptions {
        namespace: "voicaw-overlay".into(),
        layer: Layer::Overlay,
        anchor,
        // Not beside the desktop's panels but over them.
        exclusive_zone: Some(px(-1.)),
        margin: Some((margin, margin, margin, margin)),
        keyboard_interactivity,
        ..Default::default()
    })
}

fn pixels(bounds: Bounds<Pixels>, scale: f32) -> Place {
    let whole = |at: Pixels| (f32::from(at) * scale).round();
    Place {
        left: whole(bounds.left()) as i32,
        top: whole(bounds.top()) as i32,
        width: whole(bounds.size.width) as u32,
        height: whole(bounds.size.height) as u32,
    }
}

#[cfg(test)]
mod tests {
    use gpui::size;

    use super::*;

    #[test]
    fn goes_in_its_corner() {
        // The second screen, to the right of the first.
        let screen = Bounds::new(point(px(1920.), px(0.)), size(px(1000.), px(700.)));
        let at = |corner: Corner| {
            let bounds = corner.of(screen, size(px(200.), px(100.)));
            (f32::from(bounds.left()), f32::from(bounds.top()))
        };
        assert_eq!(at(Corner::TopLeft), (1936., 16.));
        assert_eq!(at(Corner::TopRight), (2704., 16.));
        assert_eq!(at(Corner::BottomLeft), (1936., 584.));
        assert_eq!(at(Corner::BottomRight), (2704., 584.));
    }
}
