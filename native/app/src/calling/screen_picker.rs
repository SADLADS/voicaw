//! Which screen or window is shared, and how (`ScreenPicker.jsx`): what there is, with a small picture of each. Where the desktop
//! asks that itself, as on Wayland, only how (`GoLiveDialog.jsx`, `StreamQualityPicker.jsx`).

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, App, ClickEvent, Context, DismissEvent, Div, ElementId, Entity, EventEmitter,
    FocusHandle, Focusable, FontWeight, ObjectFit, Render, RenderImage, Role, ScrollHandle,
    SharedString, Stateful, Task, Toggled, Window, div, img, prelude::*, px,
};
use voicaw_client::streaming::{Height, Limit, Rate};
use voicaw_screen::{Id, Look, Small, Source, looks, sources};
use voicaw_sound::{Others, Whose};

use super::games::Games;
use super::{Calling, ways};
use crate::button::{Button, Kind, Size, own_focus, ring};
use crate::dialog::{self, Dialog, actions, body};
use crate::form::tick;
use crate::form_dialog::{hint, small};
use crate::look::Looks;
use crate::named::Named;
use crate::ui::{self, TEXT, colour, text, trouble};

/// How often what there is is looked at anew.
const AGAIN: Duration = Duration::from_secs(4);
const WIDTH: f32 = 760.;
const NARROW: f32 = 440.;
/// What the dialog has beside its content, and the window beside the dialog.
const BESIDE: (f32, f32) = (50., 32.);
const LEAST: f32 = 200.;
const GAP: f32 = 12.;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Games,
    Screens,
    Windows,
}

impl Tab {
    fn of(id: Id) -> Self {
        match id {
            Id::Screen(_) => Self::Screens,
            Id::Window(_) => Self::Windows,
        }
    }

    fn label(self, cx: &App) -> SharedString {
        match self {
            Self::Games => cx.t("voice.screenPicker.games"),
            Self::Screens => cx.t("voice.screenPicker.screens"),
            Self::Windows => cx.t("voice.screenPicker.windows"),
        }
    }
}

/// A game is its window too, which can be chosen as that as well.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Chosen {
    id: Id,
    is_game: bool,
}

struct Choice {
    source: Source,
    is_game: bool,
    look: Look,
    picture: Option<Arc<RenderImage>>,
    icon: Option<Arc<RenderImage>>,
}

struct Picker {
    calling: Entity<Calling>,
    limit: Limit,
    /// None until they've been looked for. Not looked for where the desktop asks.
    there: Option<Vec<Choice>>,
    does_desktop_ask: bool,
    tab: Tab,
    /// By a press.
    is_tab_chosen: bool,
    chosen: Option<Chosen>,
    /// The one that was chosen isn't there any more.
    is_gone: bool,
    /// Whether this computer can share what's heard.
    can_share_sound: bool,
    shares_sound: bool,
    looking: Task<()>,
    starting: Option<Task<()>>,
    scroll: ScrollHandle,
    focus: FocusHandle,
}

impl EventEmitter<DismissEvent> for Picker {}

impl Focusable for Picker {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// The desktop has the person choose, and doesn't tell what there is.
fn asks(cx: &App) -> bool {
    #[cfg(feature = "drive")]
    if std::env::var_os("VOICAW_DRIVE_ASKS").is_some() {
        return true;
    }
    cfg!(target_os = "linux") && cx.compositor_name() == "Wayland"
}

/// Over the page, for as long as something can be shared.
pub fn open(calling: Entity<Calling>, window: &mut Window, cx: &mut App) {
    let Some(limit) = calling.read(cx).screen_limit() else { return };
    let does_desktop_ask = asks(cx);
    let picker = cx.new(|cx| {
        cx.observe(&calling, |this: &mut Picker, calling, cx| {
            match calling.read(cx).screen_limit() {
                Some(limit) if limit == this.limit => {}
                Some(limit) => {
                    this.limit = limit;
                    cx.notify();
                }
                None => cx.emit(DismissEvent),
            }
        })
        .detach();
        cx.on_release(|this, cx| {
            for choice in this.there.take().into_iter().flatten() {
                choice.let_go(cx);
            }
        })
        .detach();
        let can_be_heard = cx.background_spawn(async { Others::can_be_heard() });
        cx.spawn(async move |this: gpui::WeakEntity<Picker>, cx| {
            let can_be_heard = can_be_heard.await;
            let _ = this.update(cx, |this, cx| {
                this.can_share_sound = can_be_heard;
                cx.notify();
            });
        })
        .detach();
        Picker {
            calling,
            limit,
            there: None,
            does_desktop_ask,
            tab: Tab::Screens,
            is_tab_chosen: false,
            chosen: None,
            is_gone: false,
            can_share_sound: false,
            shares_sound: true,
            looking: if does_desktop_ask { Task::ready(()) } else { Picker::look(cx) },
            starting: None,
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
        }
    });
    let (title, width) =
        (cx.t("voice.screenPicker.title"), if does_desktop_ask { NARROW } else { WIDTH });
    let dialog = cx.new(|cx| Dialog::new(title, picker, cx).width(width));
    dialog::open(dialog, window, cx);
}

impl Choice {
    fn new((source, is_game): (Source, bool), look: Look) -> Self {
        let drawn = |small: &Option<Small>| {
            let small = small.clone()?;
            ui::image(small.pixels, small.width, small.height)
        };
        Self { picture: drawn(&look.picture), icon: drawn(&look.icon), source, is_game, look }
    }

    /// Their pictures would stay in the graphics card.
    fn let_go(self, cx: &mut App) {
        for image in self.picture.into_iter().chain(self.icon) {
            cx.drop_image(image, None);
        }
    }
}

impl Picker {
    /// Again and again.
    fn look(cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            let mut games = Games::default();
            loop {
                let there = cx.background_spawn(async move {
                    let sources = sources();
                    let ids: Vec<_> = sources.iter().map(|it| it.id).collect();
                    let there = sources.into_iter().zip(looks(&ids));
                    let there = there.map(|(source, look)| {
                        let is_window = matches!(source.id, Id::Window(_));
                        let is_game = is_window && games.has(source.process);
                        ((source, is_game), look)
                    });
                    (there.collect::<Vec<_>>(), games)
                });
                let (there, back) = there.await;
                games = back;
                if this.update(cx, |this, cx| this.found(there, cx)).is_err() {
                    return;
                }
                cx.background_executor().timer(AGAIN).await;
            }
        })
    }

    fn found(&mut self, there: Vec<((Source, bool), Look)>, cx: &mut Context<Self>) {
        let mut before = self.there.take().unwrap_or_default();
        let choices = there.into_iter().map(|((source, is_game), look)| {
            // Most look as they did.
            let same = before.iter().position(|it| it.source.id == source.id && it.look == look);
            match same.map(|at| before.swap_remove(at)) {
                Some(same) => Choice { source, is_game, ..same },
                None => Choice::new((source, is_game), look),
            }
        });
        let choices: Vec<_> = choices.collect();
        for old in before {
            old.let_go(cx);
        }
        if !self.is_tab_chosen {
            let has_screens = choices.iter().any(|it| Tab::of(it.source.id) == Tab::Screens);
            self.tab = match has_screens {
                _ if choices.iter().any(|it| it.is_game) => Tab::Games,
                true => Tab::Screens,
                false => Tab::Windows,
            };
        }
        self.there = Some(choices);
        cx.notify();
    }

    /// The one that's chosen, if it's still there.
    fn chosen(&self) -> Option<Chosen> {
        let mut there = self.there.iter().flatten();
        let is_it = |it: &Choice, chosen: &Chosen| {
            it.source.id == chosen.id && (it.is_game || !chosen.is_game)
        };
        self.chosen.filter(|chosen| there.any(|it| is_it(it, chosen)))
    }

    fn share(&mut self, source: ways::Source, whose: Whose, cx: &mut Context<Self>) {
        let sound = (self.can_share_sound && self.shares_sound).then_some(whose);
        self.calling.update(cx, |calling, cx| calling.share_screen(source, sound, cx));
        cx.emit(DismissEvent);
    }

    fn go_live(&mut self, cx: &mut Context<Self>) {
        #[cfg(target_os = "linux")]
        if self.does_desktop_ask {
            return self.share(ways::Source::Asked, Whose::AllButOurs, cx);
        }
        let Some(Chosen { id, is_game }) = self.chosen().filter(|_| self.starting.is_none()) else {
            return;
        };
        // It may have been closed since they were looked for.
        let there = cx
            .background_spawn(async move { sources().into_iter().find(|source| source.id == id) });
        self.starting = Some(cx.spawn(async move |this, cx| {
            let there = there.await;
            // It may have been closed meanwhile.
            let _ = this.update(cx, |this, cx| {
                this.starting = None;
                if let Some(source) = there {
                    let shared = match id {
                        Id::Window(window) if is_game => ways::Source::Game(window),
                        _ => ways::Source::This(id),
                    };
                    return this.share(shared, whose(&source), cx);
                }
                (this.is_gone, this.chosen) = (true, None);
                this.looking = Self::look(cx);
                cx.notify();
            });
        }));
    }

    fn tabs(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let has_games = self.there.iter().flatten().any(|it| it.is_game);
        let games = (has_games || self.tab == Tab::Games).then_some(("tab-games", Tab::Games));
        let usual = [("tab-screens", Tab::Screens), ("tab-windows", Tab::Windows)];
        let tabs = games.into_iter().chain(usual).map(|(id, tab)| {
            let (label, is_open) = (tab.label(cx), self.tab == tab);
            let focus = own_focus(id.into(), window, cx).tab_stop(true);
            let colours = cx.colours();
            let (front, accent) = (colour(colours.fg), colour(colours.accent));
            div()
                .id(id)
                .named(id)
                .role(Role::Tab)
                .aria_label(label.clone())
                .aria_selected(is_open)
                .track_focus(&focus)
                .relative()
                .px(px(12.))
                .py(px(6.))
                .border_b_2()
                .border_color(if is_open { accent } else { gpui::transparent_black() })
                .text_color(if is_open { front } else { colour(colours.fg_muted) })
                .hover(|it| it.text_color(front))
                .font_weight(FontWeight::MEDIUM)
                .cursor_pointer()
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    (this.tab, this.is_tab_chosen) = (tab, true);
                    cx.notify();
                }))
                .child(text(label))
                .children(ring(&focus, 0., 0., window, cx))
        });
        let tabs: Vec<_> = tabs.collect();
        let row = div().id("kinds").role(Role::TabList).flex().gap(px(4.)).children(tabs);
        let line = colour(cx.colours().border_dark);
        div().mt(px(4.)).mb(px(12.)).border_b_1().border_color(line).child(row)
    }

    /// Of a screen, which has none itself.
    fn name(&self, source: &Source, cx: &App) -> SharedString {
        if !matches!(source.id, Id::Screen(_)) {
            return source.name.clone().into();
        }
        let screens = self.there.iter().flatten().map(|it| it.source.id);
        let mut screens = screens.filter(|id| Tab::of(*id) == Tab::Screens);
        let at = screens.position(|id| id == source.id).unwrap_or(0) + 1;
        match at == 1 && screens.next().is_none() {
            true => cx.t("native.screens.entire"),
            false => cx.t_with("native.screens.one", &[("number", &at)]),
        }
    }

    fn choice(
        &self,
        choice: &Choice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let id = choice.source.id;
        let name = self.name(&choice.source, cx);
        let it = Chosen { id, is_game: self.tab == Tab::Games };
        let is_chosen = self.chosen == Some(it);
        let key: ElementId = SharedString::from(format!("{id:?} {}", it.is_game)).into();
        let focus = own_focus(key.clone(), window, cx).tab_stop(true);
        let colours = cx.colours();
        let under = colour(colours.bg_elevated_hover);
        let line = if is_chosen { colour(colours.accent) } else { gpui::transparent_black() };
        // One that fills its place has that one's corners.
        let is_filling = |it: &Small| (it.width * 9).abs_diff(it.height * 16) <= 16;
        let round = if choice.look.picture.as_ref().is_some_and(is_filling) { 4. } else { 0. };
        let picture = choice
            .picture
            .clone()
            .map(|it| img(it).size_full().object_fit(ObjectFit::ScaleDown).rounded(px(round)));
        let icon = choice.icon.clone().map(|it| img(it).flex_none().size(px(16.)));
        let place = div()
            .w_full()
            .aspect_ratio(16. / 9.)
            .rounded(px(4.))
            .overflow_hidden()
            .bg(colour(colours.bg_base))
            .children(picture);
        let called = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .min_w_0()
            .text_size(px(14.4))
            .children(icon)
            .child(div().min_w_0().truncate().child(text(name.clone())));
        div()
            .id(key)
            .named_as(|| format!("source {name}"))
            .role(Role::ListBoxOption)
            .aria_label(name.clone())
            .aria_selected(is_chosen)
            .track_focus(&focus)
            .relative()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(6.))
            .p(px(6.))
            .border_2()
            .border_color(line)
            .rounded(px(8.))
            .bg(colour(colours.bg_subtle))
            .hover(move |it| it.bg(under))
            .cursor_pointer()
            .on_click(cx.listener(move |this, click: &ClickEvent, _, cx| {
                (this.chosen, this.is_gone) = (Some(it), false);
                if click.click_count() == 2 {
                    this.go_live(cx);
                }
                cx.notify();
            }))
            .child(place)
            .child(called)
            .children(ring(&focus, 8., 2., window, cx))
    }

    fn sound(&self, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let label = cx.t("voice.screenPicker.shareSound");
        let focus = own_focus("share-sound".into(), window, cx).tab_stop(true);
        div()
            .id("share-sound")
            .named("share-sound")
            .role(Role::CheckBox)
            .aria_label(label.clone())
            .aria_toggled(if self.shares_sound { Toggled::True } else { Toggled::False })
            .track_focus(&focus)
            .mr_auto()
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(14.4))
            .child(tick(self.shares_sound, 13., &focus, window, cx))
            .child(text(label))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.shares_sound = !this.shares_sound;
                cx.notify();
            }))
    }

    fn choices(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(there) = &self.there else {
            return hint(cx.t("voice.screenPicker.looking"), cx);
        };
        let shown = there.iter().filter(|it| match self.tab {
            Tab::Games => it.is_game,
            tab => Tab::of(it.source.id) == tab,
        });
        let shown: Vec<_> = shown.map(|it| self.choice(it, window, cx)).collect();
        if shown.is_empty() {
            let none = match self.tab {
                Tab::Games => cx.t("voice.screenPicker.noGames"),
                Tab::Screens => cx.t("voice.screenPicker.noScreens"),
                Tab::Windows => cx.t("voice.screenPicker.noWindows"),
            };
            return hint(none, cx);
        }
        let wide = WIDTH.min(f32::from(window.viewport_size().width) - BESIDE.1) - BESIDE.0;
        let across = ((wide + GAP) / (LEAST + GAP)).floor().max(1.) as u16;
        div()
            .id("sources")
            .role(Role::ListBox)
            .aria_label(self.tab.label(cx))
            .grid()
            .grid_cols(across)
            .gap(px(GAP))
            .children(shown)
            .into_any_element()
    }
}

/// On Windows a window's sound is its program's. Linux doesn't always say whose a window is: there it's everybody's, as for
/// a screen.
fn whose(source: &Source) -> Whose {
    #[cfg(windows)]
    if matches!(source.id, Id::Window(_)) {
        return Whose::Program(source.process);
    }
    let _ = source;
    Whose::AllButOurs
}

/// One of a few, side by side.
struct Few<T> {
    label: SharedString,
    /// What each is, what it's called, and whether it can be chosen.
    all: Vec<(T, &'static str, SharedString, bool)>,
    chosen: T,
    choose: fn(T, &mut App),
}

impl<T: Copy + PartialEq + 'static> Few<T> {
    fn show(self, window: &mut Window, cx: &mut Context<Picker>) -> Div {
        let Self { label, all, chosen, choose } = self;
        let last = all.len() - 1;
        let each = all.into_iter().enumerate().map(|(at, (one, id, name, is_allowed))| {
            let is_chosen = one == chosen;
            let focus = own_focus(id.into(), window, cx).tab_stop(is_allowed);
            let colours = cx.colours();
            let (front, behind) = match is_chosen {
                true => (colours.on_accent, colours.accent),
                false if is_allowed => (colours.fg, colours.bg_elevated),
                false => (colours.placeholder, colours.bg_elevated),
            };
            let under = colour(colours.bg_elevated_hover);
            div()
                .id(id)
                .named(id)
                .role(Role::RadioButton)
                .aria_label(name.clone())
                .aria_selected(is_chosen)
                .track_focus(&focus)
                .relative()
                .px(px(12.))
                .py(px(5.))
                .when(at > 0, |it| it.border_l_1().border_color(colour(colours.border_light)))
                // Nothing cuts them off at the round corners.
                .when(at == 0, |it| it.rounded_l(px(5.)))
                .when(at == last, |it| it.rounded_r(px(5.)))
                .bg(colour(behind))
                .text_color(colour(front))
                .when(is_allowed, |it| {
                    it.cursor_pointer()
                        .when(!is_chosen, |it| it.hover(move |it| it.bg(under)))
                        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                            choose(one, cx);
                            cx.notify();
                        }))
                })
                .child(text(name))
                .children(ring(&focus, 0., 0., window, cx))
        });
        let each: Vec<_> = each.collect();
        let colours = cx.colours();
        let title = || {
            div()
                .text_size(px(12.8))
                .line_height(px(19.2))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colour(colours.fg_muted))
                .child(text(label.clone()))
        };
        // The stylesheet has the title float, which makes the whole as much wider as that is.
        let room = title().h_0().overflow_hidden().invisible();
        let row = div()
            .id(label.clone())
            .role(Role::RadioGroup)
            .aria_label(label.clone())
            .flex()
            .border_1()
            .border_color(colour(colours.border_light))
            .rounded(px(6.))
            .text_size(px(14.4))
            .line_height(px(21.6))
            .children(each);
        let field = div().flex().flex_col().items_start().child(title().mb(px(6.))).child(row);
        div().flex().child(field).child(room)
    }
}

/// How large and how often, as it's really sent.
fn quality(limit: Limit, window: &mut Window, cx: &mut Context<Picker>) -> Div {
    let now = cx.settings().stream_quality.within(limit);
    let height = |height| match height {
        Height::Low => ("height-720", "voice.streamQuality.resolutions.720"),
        Height::High => ("height-1080", "voice.streamQuality.resolutions.1080"),
        Height::Source => ("height-source", "voice.streamQuality.resolutions.source"),
    };
    let rate = |rate| match rate {
        Rate::Slow => "rate-15",
        Rate::Smooth => "rate-30",
        Rate::Fast => "rate-60",
    };
    let fps =
        |rate: Rate, cx: &App| cx.t_with("voice.streamQuality.fps", &[("fps", &rate.per_second())]);
    let heights = Few {
        label: cx.t("voice.streamQuality.resolution"),
        all: Height::ALL
            .map(|it| (it, height(it).0, cx.t(height(it).1), limit.allows_height(it)))
            .into(),
        chosen: now.height,
        choose: |height, cx| cx.change_settings(|it| it.stream_quality.height = height),
    };
    let rates = Few {
        label: cx.t("voice.streamQuality.frameRate"),
        all: Rate::ALL.map(|it| (it, rate(it), fps(it, cx), limit.allows_rate(it))).into(),
        chosen: now.rate,
        choose: |rate, cx| cx.change_settings(|it| it.stream_quality.rate = rate),
    };
    let most = limit.most();
    let limited = (limit != Limit::NONE).then(|| {
        let (resolution, fps) = (cx.t(height(most.height).1), most.rate.per_second());
        let values: [(_, &dyn std::fmt::Display); 2] = [("resolution", &resolution), ("fps", &fps)];
        let words = cx.t_with("voice.streamQuality.limited", &values);
        div().w_full().named("quality-limited").child(hint(words, cx)).my(px(-4.))
    });
    div()
        .flex()
        .flex_wrap()
        .gap_x(px(24.))
        .gap_y(px(12.))
        .mt(px(12.))
        .mb(px(4.))
        .child(heights.show(window, cx))
        .child(rates.show(window, cx))
        .children(limited)
}

impl Render for Picker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut inside = Vec::new();
        if !self.does_desktop_ask {
            inside.push(self.tabs(window, cx).into_any_element());
            if self.is_gone {
                let gone = trouble(cx.t("voice.screenPicker.gone"), cx).mt(px(8.)).mb(px(16.));
                inside.push(gone.into_any_element());
            }
            inside.push(self.choices(window, cx));
            if self.tab == Tab::Games {
                let note = small(cx.t("voice.screenPicker.gamesNote"), cx).mt(px(12.));
                inside.push(note.text_size(px(13.6)).line_height(px(20.4)).into_any_element());
            }
        }
        inside.push(quality(self.limit, window, cx).into_any_element());
        if self.does_desktop_ask {
            inside.push(hint(cx.t("native.screens.desktopAsks"), cx));
        }
        let is_ready = self.does_desktop_ask || self.chosen().is_some();
        let cancel = Button::new("cancel", cx.t("common.cancel"))
            .kind(Kind::Secondary)
            .size(Size::Small)
            .called("cancel")
            .on_press(cx.listener(|_, _, _, cx| cx.emit(DismissEvent)));
        let go_live = Button::new("go-live", cx.t("voice.screenPicker.goLive"))
            .size(Size::Small)
            .called("go-live")
            .disabled(!is_ready || self.starting.is_some())
            .on_press(cx.listener(|this, _, _, cx| this.go_live(cx)));
        let sound = self.can_share_sound.then(|| self.sound(window, cx));
        div()
            .track_focus(&self.focus)
            .min_h_0()
            .flex()
            .flex_col()
            .text_size(px(TEXT))
            .child(body(&self.scroll, inside, window, cx))
            .child(actions(cx).children(sound).child(cancel).child(go_live))
    }
}
