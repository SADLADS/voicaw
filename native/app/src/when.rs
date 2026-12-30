//! A date and a time on a form, typed a part at a time, or picked: what a browser has for `<input type="date">` and `"time"`.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    Anchor, AnyElement, App, Bounds, Context, Deferred, Div, EventEmitter, FocusHandle, Focusable,
    FontWeight, KeyDownEvent, MouseButton, Pixels, Render, Role, SharedString, Stateful, Window,
    anchored, deferred, div, point, prelude::*, px,
};
use jiff::{ToSpan, civil, tz::TimeZone};
use voicaw_client::dates::Moment;
use voicaw_client::dates::typed::{After, Part, Typed, weeks_of};
use voicaw_client::theme::{RADIUS_LG, RADIUS_MD, TEXT_MD, TEXT_SM};

use crate::assets::icon;
use crate::clock::now;
use crate::look::Looks;
use crate::menu::{self, Entry, Item};
use crate::named::Named;
use crate::ui::{TEXT, colour, icon, lifted, placed, text};

/// How wide and high a day is.
const DAY: f32 = 32.;

type Place = Rc<Cell<Bounds<Pixels>>>;

pub enum WhenEvent {
    Changed,
    /// Enter was pressed.
    Submitted,
}

pub struct When {
    typed: Typed,
    /// By part.
    parts: [FocusHandle; 6],
    /// The day the keyboard's at, while it's open.
    calendar: Option<civil::Date>,
    calendar_focus: FocusHandle,
    date_place: Place,
    time_place: Place,
    /// The button's pressed while its calendar is open, which only closes it.
    closes: bool,
}

impl EventEmitter<WhenEvent> for When {}

impl Focusable for When {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        let ([first, ..], _) = cx.dates().parts();
        self.parts[first as usize].clone()
    }
}

/// Noon of that day, to say when it is.
fn moment(day: civil::Date) -> Moment {
    let there = day.at(12, 0, 0, 0).to_zoned(TimeZone::UTC);
    let at = there.map_or(0, |there| there.timestamp().as_millisecond());
    Moment::within(at, &TimeZone::UTC)
}

fn today() -> civil::Date {
    let there = Moment::here(now());
    let small = |it: u8| i8::try_from(it).unwrap_or(1);
    let year = i16::try_from(there.year).unwrap_or(1970);
    civil::Date::new(year, small(there.month), small(there.day)).unwrap_or(civil::Date::ZERO)
}

impl When {
    /// `at`: in seconds.
    pub fn new(at: i64, cx: &mut Context<Self>) -> Self {
        Self {
            typed: Typed::new(at, cx.dates().counts_twice(), &TimeZone::system()),
            parts: std::array::from_fn(|_| cx.focus_handle()),
            calendar: None,
            calendar_focus: cx.focus_handle(),
            date_place: Rc::default(),
            time_place: Rc::default(),
            closes: false,
        }
    }

    /// In seconds. None if it isn't all there, or there's no such day.
    pub fn at(&self) -> Option<i64> {
        self.typed.at(&TimeZone::system())
    }

    /// Whether one was open.
    pub fn close_calendar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.calendar.take().is_none() {
            return false;
        }
        if self.calendar_focus.is_focused(window) {
            window.focus(&self.focus_handle(cx), cx);
        }
        cx.notify();
        true
    }

    fn open_calendar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.calendar = Some(self.typed.date().unwrap_or_else(today));
        window.focus(&self.calendar_focus, cx);
        cx.notify();
    }

    /// Half hours, as many as a day has.
    fn open_times(&self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = self.typed.time();
        let entries = (0..48_i8).map(|half| {
            let time = civil::time(half / 2, half % 2 * 30, 0, 0);
            let at = moment(civil::date(2000, 1, 1));
            let at = Moment {
                hour: time.hour().unsigned_abs(),
                minute: time.minute().unsigned_abs(),
                ..at
            };
            let this = cx.weak_entity();
            let item = Item::new(cx.dates().time(at)).chosen(chosen == Some(time));
            Entry::from(item.on_pick(move |_, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.typed.set_time(time);
                    this.changed(cx);
                });
            }))
        });
        let entries: Vec<_> = entries.collect();
        menu::open(cx.t("chat.timestampDialog.time"), self.time_place.get(), entries, window, cx);
    }

    fn pick(&mut self, day: civil::Date, window: &mut Window, cx: &mut Context<Self>) {
        self.typed.set_date(day);
        self.close_calendar(window, cx);
        self.changed(cx);
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        cx.emit(WhenEvent::Changed);
        cx.notify();
    }

    /// Those that are typed one after the other: `of`'s and the ones in the same field.
    fn beside(of: Part, counts_twice: bool, cx: &App) -> Vec<Part> {
        match of {
            Part::Year | Part::Month | Part::Day => cx.dates().parts().0.to_vec(),
            _ if counts_twice => vec![Part::Hour, Part::Minute, Part::Half],
            _ => vec![Part::Hour, Part::Minute],
        }
    }

    fn go(&self, from: Part, is_back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let all = Self::beside(from, self.typed.counts_twice(), cx);
        let Some(at) = all.iter().position(|one| *one == from) else { return };
        let to = if is_back { at.checked_sub(1) } else { Some(at + 1) };
        if let Some(to) = to.and_then(|to| all.get(to)) {
            window.focus(&self.parts[*to as usize], cx);
        }
    }

    fn key(
        &mut self,
        part: Part,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = &event.keystroke;
        let held = key.modifiers;
        if held.control || held.platform {
            return;
        }
        let is_date = matches!(part, Part::Year | Part::Month | Part::Day);
        match key.key.as_str() {
            "down" if held.alt && is_date => self.open_calendar(window, cx),
            "space" if is_date => self.open_calendar(window, cx),
            "down" if held.alt => self.open_times(window, cx),
            "space" => self.open_times(window, cx),
            "left" => self.go(part, true, window, cx),
            "right" => self.go(part, false, window, cx),
            "up" | "down" => {
                let now = Typed::new(now() / 1000, self.typed.counts_twice(), &TimeZone::system());
                let by = if key.key == "up" { 1 } else { -1 };
                self.typed.step(part, by, &now);
                self.changed(cx);
            }
            "backspace" | "delete" => {
                self.typed.clear(part);
                self.changed(cx);
            }
            "enter" => cx.emit(WhenEvent::Submitted),
            _ => {
                let typed = key.key_char.as_ref().and_then(|it| it.chars().next());
                let Some(typed) = typed.filter(|_| !held.alt) else { return };
                if let Some(digit) = typed.to_digit(10).and_then(|digit| u8::try_from(digit).ok()) {
                    if self.typed.digit(part, digit) == After::Next {
                        self.go(part, false, window, cx);
                    }
                    self.changed(cx);
                } else if part == Part::Half {
                    // By how each half starts.
                    let starts = |is_after: bool| {
                        let half = cx.dates().half(is_after).to_lowercase();
                        half.chars().next() == typed.to_lowercase().next()
                    };
                    if starts(false) != starts(true) {
                        self.typed.set_half(starts(true));
                        self.changed(cx);
                    }
                } else if matches!(typed, '/' | '-' | '.' | ':' | ',') {
                    self.go(part, false, window, cx);
                } else {
                    return;
                }
            }
        }
        cx.stop_propagation();
    }

    fn part(&self, part: Part, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let colours = cx.colours();
        let focus = self.parts[part as usize].clone().tab_stop(true);
        let is_here = focus.is_focused(window);
        let value = self.typed.part(part);
        let shown: SharedString = match (part, value) {
            (Part::Half, Some(half)) => cx.dates().half(half == 1).into(),
            (Part::Year, Some(year)) => format!("{year:04}").into(),
            (_, Some(it)) => format!("{it:02}").into(),
            (Part::Year, None) => "----".into(),
            (_, None) => "--".into(),
        };
        let is_date = matches!(part, Part::Year | Part::Month | Part::Day);
        let label = if is_date { "chat.timestampDialog.date" } else { "chat.timestampDialog.time" };
        div()
            .id(("part", part as usize))
            .role(Role::SpinButton)
            .aria_label(format!("{}: {shown}", cx.t(label)))
            .track_focus(&focus)
            .px(px(1.))
            .rounded(px(2.))
            .when(value.is_none(), |it| it.text_color(colour(colours.placeholder)))
            .when(is_here, |it| it.bg(colour(colours.accent)).text_color(colour(colours.on_accent)))
            .on_key_down(cx.listener(move |this, event, window, cx| {
                this.key(part, event, window, cx);
            }))
            .child(text(shown))
    }

    /// One of the two, with `parts` in it and a button for picking.
    fn field(
        &self,
        is_date: bool,
        parts: Vec<AnyElement>,
        of: Vec<Part>,
        opens: impl IntoElement,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let colours = cx.colours();
        let place = if is_date { &self.date_place } else { &self.time_place };
        let has_it = of.iter().any(|part| self.parts[*part as usize].is_focused(window));
        let line = if has_it { colours.accent } else { colours.border_dark };
        let first = self.parts[of[0] as usize].clone();
        let inside = div()
            .id(if is_date { "date" } else { "time" })
            .relative()
            .flex()
            .items_center()
            .justify_between()
            .px(px(12.))
            .py(px(6.))
            .border_1()
            .border_color(colour(line))
            .rounded(px(RADIUS_MD))
            .bg(colour(colours.bg_base))
            .text_size(px(TEXT))
            .line_height(px(24.))
            .child(placed(place))
            // Beside its parts.
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                if !window.default_prevented() {
                    window.focus(&first, cx);
                    window.prevent_default();
                }
            })
            .child(div().flex().children(parts))
            .child(opens);
        div().flex_1().min_w_0().child(inside)
    }

    fn opener(
        id: &'static str,
        path: &'static str,
        label: SharedString,
        cx: &App,
    ) -> Stateful<Div> {
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(label)
            .flex_none()
            .size(px(20.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .child(icon(path).size(px(15.)).text_color(colour(cx.colours().fg)))
    }

    fn calendar_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = self.calendar else { return };
        let to = match event.keystroke.key.as_str() {
            "left" => at.saturating_sub(1.day()),
            "right" => at.saturating_add(1.day()),
            "up" => at.saturating_sub(1.week()),
            "down" => at.saturating_add(1.week()),
            "pageup" => at.saturating_sub(1.month()),
            "pagedown" => at.saturating_add(1.month()),
            "home" => at.first_of_month(),
            "end" => at.last_of_month(),
            "enter" | "space" => {
                cx.stop_propagation();
                return self.pick(at, window, cx);
            }
            "escape" | "tab" => {
                self.close_calendar(window, cx);
                return cx.stop_propagation();
            }
            _ => return,
        };
        self.calendar = Some(to);
        cx.stop_propagation();
        cx.notify();
    }

    fn turn(
        &self,
        id: &'static str,
        path: &'static str,
        months: i64,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let colours = cx.colours();
        let (lit, front) = (colour(colours.bg_elevated_hover), colour(colours.fg_muted));
        div()
            .id(id)
            .role(Role::Button)
            .size(px(28.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.))
            .cursor_pointer()
            .hover(|it| it.bg(lit))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.calendar = this.calendar.map(|at| at.saturating_add(months.months()));
                cx.notify();
            }))
            .child(icon(path).size(px(13.)).text_color(front))
            .named(id)
    }

    fn calendar(&self, cx: &mut Context<Self>) -> Option<Deferred> {
        let at = self.calendar?;
        let (colours, dates) = (cx.colours(), cx.dates());
        let (chosen, today) = (self.typed.date(), today());
        let days = weeks_of(at, dates.starts_on_sunday());
        let muted = colour(colours.fg_muted);
        let lit = colour(colours.bg_elevated_hover);
        let accent = colour(colours.accent);
        let names = days[..7].iter().map(|day| {
            div()
                .w(px(DAY))
                .flex()
                .justify_center()
                .text_size(px(TEXT_SM))
                .line_height(px(24.))
                .text_color(muted)
                .child(text(dates.short_weekday(moment(*day))))
        });
        let names = div().flex().children(names);
        let weeks = days.chunks(7).enumerate().map(|(week, days)| {
            let days = days.iter().enumerate().map(|(index, day)| {
                let day = *day;
                let is_chosen = chosen == Some(day);
                let is_other = day.month() != at.month();
                let one = div()
                    .id(("day", week * 7 + index))
                    .role(Role::Button)
                    .aria_label(format!(
                        "{} {}",
                        dates.weekday(moment(day)),
                        dates.long_date(moment(day))
                    ))
                    .aria_selected(is_chosen)
                    .size(px(DAY))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.))
                    .border_1()
                    .border_color(if day == at {
                        accent
                    } else if day == today {
                        muted
                    } else {
                        gpui::transparent_black()
                    })
                    .text_size(px(TEXT_MD))
                    .cursor_pointer()
                    .when(is_other, |it| it.text_color(muted))
                    .map(|it| match is_chosen {
                        true => it.bg(accent).text_color(colour(colours.on_accent)),
                        false => it.hover(|it| it.bg(lit)),
                    })
                    .on_click(cx.listener(move |this, _, window, cx| this.pick(day, window, cx)))
                    .child(text(day.day().to_string()));
                if day == at { one.named("day").into_any_element() } else { one.into_any_element() }
            });
            div().flex().children(days.collect::<Vec<_>>())
        });
        let weeks: Vec<_> = weeks.collect();
        let back = self.turn("month-before", icon::CHEVRON_LEFT, -1, cx);
        let on = self.turn("month-after", icon::CHEVRON_RIGHT, 1, cx);
        let month = div()
            .text_size(px(TEXT_MD))
            .font_weight(FontWeight::SEMIBOLD)
            .child(text(dates.month_and_year(moment(at))));
        let head = div().flex().items_center().justify_between().mb(px(4.));
        let inside = div()
            .id("calendar")
            .role(Role::Dialog)
            .aria_label(cx.t("chat.timestampDialog.date"))
            .track_focus(&self.calendar_focus)
            .on_key_down(cx.listener(Self::calendar_key))
            .occlude()
            .p(px(10.))
            .border_1()
            .border_color(colour(colours.border_dark))
            .rounded(px(RADIUS_LG))
            .bg(colour(colours.bg_elevated))
            .text_color(colour(colours.fg))
            .shadow(lifted(colours))
            // After what's pressed has heard of it: that may be the button that opened this.
            .on_mouse_down_out(cx.listener(|_, _, window, cx| {
                cx.defer_in(window, |this, window, cx| {
                    if !this.closes {
                        this.close_calendar(window, cx);
                    }
                });
            }))
            .child(head.child(back).child(month).child(on))
            .child(names)
            .children(weeks)
            .named("calendar");
        let place = self.date_place.get();
        let at = point(place.left(), place.bottom() + px(6.));
        let placed = anchored().position(at).anchor(Anchor::TopLeft).snap_to_window();
        Some(deferred(placed.child(inside)).with_priority(1))
    }
}

impl Render for When {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.parts.iter().any(|part| part.is_focused(window)) {
            self.typed.stop();
        }
        let between = |it: &'static str| div().child(text(it)).into_any_element();
        let (order, separator) = cx.dates().parts();
        let mut date = Vec::new();
        for (at, part) in order.into_iter().enumerate() {
            if at > 0 {
                date.push(between(separator));
            }
            date.push(self.part(part, window, cx).into_any_element());
        }
        let mut time = vec![
            self.part(Part::Hour, window, cx).into_any_element(),
            between(":"),
            self.part(Part::Minute, window, cx).into_any_element(),
        ];
        let mut of_time = vec![Part::Hour, Part::Minute];
        if self.typed.counts_twice() {
            time.push(div().w(px(4.)).into_any_element());
            time.push(self.part(Part::Half, window, cx).into_any_element());
            of_time.push(Part::Half);
        }
        let (date_label, time_label) =
            (cx.t("chat.timestampDialog.date"), cx.t("chat.timestampDialog.time"));
        let opens_date = Self::opener("open-calendar", icon::CALENDAR, date_label, cx)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.closes = this.calendar.is_some()),
            )
            .on_click(cx.listener(|this, _, window, cx| {
                if std::mem::take(&mut this.closes) {
                    this.close_calendar(window, cx);
                } else {
                    this.open_calendar(window, cx);
                }
            }))
            .named("open-calendar");
        let opens_time = Self::opener("open-times", icon::CLOCK, time_label, cx)
            .on_click(cx.listener(|this, _, window, cx| this.open_times(window, cx)))
            .named("open-times");
        let date = self.field(true, date, order.to_vec(), opens_date, window, cx);
        let time = self.field(false, time, of_time, opens_time, window, cx);
        div()
            .flex()
            .gap(px(8.))
            .child(date.named("date"))
            .child(time.named("time"))
            .children(self.calendar(cx))
    }
}
