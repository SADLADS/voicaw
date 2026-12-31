//! The window's own title bar (`DesktopTitleBar.jsx`): the page's title, and minimise, maximise and close. The rest of it
//! moves the window.

use gpui::{
    AnyElement, App, Context, Decorations, Entity, FontWeight, MouseButton, Render, Role,
    SharedString, Stateful, Window, WindowControlArea, div, prelude::*, px,
};
use voicaw_client::pages::Route;
use voicaw_client::theme::{RADIUS_SM, TEXT_SM};

use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::guild_icon::{Look, guild_icon};
use crate::home::Home;
use crate::look::Looks;
use crate::named::Named;
use crate::pages::Pages;
use crate::session::Sessions;
use crate::shell::{NAME, Shell};
use crate::ui::{colour, icon, text, tip};

pub const HEIGHT: f32 = 32.;

pub struct TitleBar {
    pages: Entity<Pages>,
    /// Whoever's logged in, once they are: it knows what guilds are called.
    home: Option<Entity<Home>>,
    /// Of a window that has only one thing in it: what it's called.
    only: Option<SharedString>,
    closes: fn(&mut Window, &mut App),
    /// What the system calls the window by now.
    called: SharedString,
    /// Pressed, but not moved yet: a click moves nothing.
    is_pressed: bool,
}

impl TitleBar {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_window_activation(window, |_, _, cx| cx.notify()).detach();
        cx.observe_window_bounds(window, |_, _, cx| cx.notify()).detach();
        let pages = Pages::of(cx);
        cx.observe(&pages, |_, _, cx| cx.notify()).detach();
        Self {
            pages,
            home: None,
            only: None,
            closes: Shell::close,
            called: NAME.into(),
            is_pressed: false,
        }
    }

    /// Of another window than the app's own, which `closes` closes.
    pub fn called(
        name: SharedString,
        closes: fn(&mut Window, &mut App),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self { only: Some(name.clone()), called: name, closes, ..Self::new(window, cx) }
    }

    /// The system hears of it when it's next drawn.
    pub fn rename(&mut self, name: SharedString) {
        self.only = Some(name);
    }

    /// Back and forward, on every page.
    fn moves(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (back, forward) = self.pages.read(cx).can_go();
        let words = (cx.t("app.titleBar.back"), cx.t("app.titleBar.forward"));
        let colours = cx.side_colours();
        let mut move_button =
            |id: &'static str,
             label: SharedString,
             path,
             can: bool,
             go: fn(&mut Pages, &mut Context<Pages>)| {
                let focus = own_focus(id.into(), window, cx).tab_stop(can);
                div()
                    .id(id)
                    .named(id)
                    .group(id)
                    .role(Role::Button)
                    .aria_label(label.clone())
                    .tooltip(tip(label))
                    .track_focus(&focus)
                    .relative()
                    .occlude()
                    .w(px(26.))
                    .h(px(24.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(RADIUS_SM))
                    // Whoever was typing goes on.
                    .on_mouse_down(MouseButton::Left, |_, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                    })
                    .child(
                        icon(path)
                            .size(px(13.))
                            .text_color(colour(colours.fg_muted))
                            .when(can, |it| {
                                it.group_hover(id, |icon| icon.text_color(colour(colours.fg)))
                            }),
                    )
                    .children(ring(&focus, RADIUS_SM, 0., window, cx))
                    .when(!can, |it| it.opacity(0.35))
                    .when(can, |it| {
                        let pages = self.pages.clone();
                        it.hover(|it| it.bg(colour(colours.bg_hover)))
                            .on_click(move |_, _, cx| pages.update(cx, go))
                    })
            };
        div()
            .flex()
            .gap(px(2.))
            .child(move_button("back", words.0, icon::ARROW_LEFT, back, Pages::back))
            .child(move_button("forward", words.1, icon::ARROW_RIGHT, forward, Pages::forward))
    }

    /// The picture of the one that's open.
    fn guild(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Some(Route::Guild { guild, .. }) = self.pages.read(cx).now().cloned() else {
            return None;
        };
        let home = self.home.clone().filter(|_| self.only.is_none())?;
        let sessions = Sessions::of(cx);
        let colours = cx.side_colours();
        let shades = (colour(colours.fg), colour(colours.bg_elevated));
        let look = Look { side: 18., corner: RADIUS_SM, letters: 8., shades };
        let store = &sessions.read(cx).config().s3_endpoint;
        Some(guild_icon(home.read(cx).guilds().guild(guild)?, look, store))
    }

    fn window_buttons(&self, window: &Window, cx: &Context<Self>) -> impl IntoElement {
        let is_big = window.is_maximized() || window.is_fullscreen();
        let maximise = if is_big {
            (cx.t("app.titleBar.restore"), icon::WINDOW_RESTORE)
        } else {
            (cx.t("app.titleBar.maximise"), icon::WINDOW_MAXIMISE)
        };
        let controls = window.window_controls();
        div()
            .flex()
            .h_full()
            .when(controls.minimize, |all| {
                let words = (cx.t("app.titleBar.minimise"), icon::WINDOW_MINIMISE);
                let button =
                    button("minimise", words, WindowControlArea::Min, cx).named("minimise");
                all.child(on_press(button, |window, _| window.minimize_window()))
            })
            .when(controls.maximize, |all| {
                let button =
                    button("maximise", maximise, WindowControlArea::Max, cx).named("maximise");
                all.child(on_press(button, |window, _| {
                    if window.is_fullscreen() {
                        window.toggle_fullscreen()
                    } else {
                        window.zoom_window()
                    }
                }))
            })
            .child({
                let words = (cx.t("app.titleBar.close"), icon::WINDOW_CLOSE);
                let button = button("close", words, WindowControlArea::Close, cx).named("close");
                on_press(button, self.closes)
            })
    }
}

fn button(
    id: &'static str,
    (label, path): (SharedString, &'static str),
    area: WindowControlArea,
    cx: &Context<TitleBar>,
) -> Stateful<gpui::Div> {
    let colours = cx.side_colours();
    let (behind, front) = match area {
        WindowControlArea::Close => (colours.danger, colours.on_accent),
        _ => (colours.bg_hover, colours.fg),
    };
    div()
        .id(id)
        .group(id)
        .role(Role::Button)
        .aria_label(label.clone())
        .tooltip(tip(label))
        // Under the pointer it's this, not the bar that moves the window.
        .occlude()
        .window_control_area(area)
        .w(px(44.))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .hover(|button| button.bg(colour(behind)))
        .child(
            icon(path)
                .size(px(12.))
                .text_color(colour(colours.fg_muted))
                .group_hover(id, |icon| icon.text_color(colour(front))),
        )
}

/// Windows presses these three itself, by their areas, and shows its layouts over the second.
fn on_press(
    button: Stateful<gpui::Div>,
    press: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<gpui::Div> {
    if cfg!(windows) { button } else { button.on_click(move |_, window, cx| press(window, cx)) }
}

impl Render for TitleBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colours = cx.side_colours();
        // Where a system insists on its own title bar, that one has the buttons.
        let has_buttons =
            cfg!(windows) || matches!(window.window_decorations(), Decorations::Client { .. });
        let home = Home::of(cx);
        if self.home != home {
            if let Some(home) = &home {
                cx.observe(home, |_, _, cx| cx.notify()).detach();
            }
            self.home = home;
        }
        let title = self.only.clone().unwrap_or_else(|| self.pages.read(cx).title(cx));
        if self.called != title {
            window.set_window_title(&title);
            self.called = title.clone();
        }
        let side = || div().flex_1().min_w_0().h_full().flex().items_center();
        div()
            .id("title-bar")
            .named("title-bar")
            .window_control_area(WindowControlArea::Drag)
            .flex_none()
            .h(px(HEIGHT))
            .w_full()
            .flex()
            .items_center()
            .bg(colour(colours.bg_rail))
            .text_size(px(TEXT_SM))
            .on_mouse_down(MouseButton::Left, cx.listener(|bar, _, _, _| bar.is_pressed = true))
            .on_mouse_up(MouseButton::Left, cx.listener(|bar, _, _, _| bar.is_pressed = false))
            .on_mouse_down_out(cx.listener(|bar, _, _, _| bar.is_pressed = false))
            .on_mouse_move(cx.listener(|bar, moved: &gpui::MouseMoveEvent, window, _| {
                if std::mem::take(&mut bar.is_pressed) && moved.dragging() {
                    window.start_window_move();
                }
            }))
            .when(!cfg!(windows), |bar| {
                bar.on_click(|click, window, _| {
                    if click.click_count() == 2 {
                        window.zoom_window();
                    }
                })
                .on_mouse_down(MouseButton::Right, |press, window, _| {
                    window.show_window_menu(press.position);
                })
            })
            .child(
                side()
                    .pl(px(8.))
                    .when(self.only.is_none(), |side| side.child(self.moves(window, cx))),
            )
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_color(colour(colours.fg))
                    .font_weight(FontWeight::SEMIBOLD)
                    .when(!window.is_window_active(), |title| title.opacity(0.6))
                    .children(self.guild(cx))
                    .child(
                        div()
                            .min_w_0()
                            .named_as(|| format!("title {title}"))
                            .truncate()
                            .child(text(title.clone())),
                    ),
            )
            .child(
                side()
                    .justify_end()
                    .when(has_buttons, |side| side.child(self.window_buttons(window, cx))),
            )
    }
}
