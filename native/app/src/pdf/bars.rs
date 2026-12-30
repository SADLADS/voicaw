//! What's round a PDF's pages: the bar over them, the one for finding, and its contents.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, DismissEvent, Div, Entity, Focusable,
    KeyDownEvent, MouseButton, PathBuilder, Pixels, Role, SharedString, Stateful, TextRun, Window,
    canvas, div, point, prelude::*, px, size,
};
use voicaw_client::editor::Field;
use voicaw_client::theme::RADIUS_SM;
use voicaw_pdf::{Heading, Target};

use super::reader::Reader;
use super::{Found, Zoom};
use crate::assets::{FONT, icon};
use crate::button::{own_focus, ring};
use crate::form::field_with;
use crate::look::Looks;
use crate::menu::{self, Item};
use crate::message_box::MessageBox;
use crate::named::Named;
use crate::picture_menu;
use crate::reader::{self, Entry, Tool};
use crate::ui::{TEXT, colour, icon, placed, text, tip};
use crate::voice::tabular;

/// How wide and high the fields of the bar are, with their lines.
const NUMBER: (f32, f32) = (56., 32.);
const FIND: f32 = 48.;
const SCALES: [f32; 7] = [0.5, 0.75, 1., 1.25, 1.5, 2., 3.];

pub(super) fn number_field(window: &mut Window, cx: &mut App) -> Entity<MessageBox> {
    let field =
        cx.new(|cx| MessageBox::field(Field::Line, "1", None, "".into(), "".into(), window, cx));
    centre(&field, window, cx);
    field
}

/// Its text in its middle.
pub(super) fn centre(field: &Entity<MessageBox>, window: &Window, cx: &mut App) {
    let typed = field.read(cx).editor().text().to_owned();
    let beside = ((px(NUMBER.0 - 2.) - width(typed.into(), window)) / 2.).max(px(6.)).floor();
    field.update(cx, |field, cx| {
        field.set_padding(size(beside, px(3.)));
        cx.notify();
    });
}

fn width(words: SharedString, window: &Window) -> Pixels {
    let run = TextRun { len: words.len(), font: gpui::font(FONT), ..Default::default() };
    window.text_system().shape_line(words, px(TEXT), &[run], None).width()
}

/// One of the buttons in these.
impl Reader {
    pub(super) fn bar(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let closes = cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(DismissEvent));
        let close = Tool::new("close-pdf", icon::XMARK, cx.t("media.pdf.close"));
        let close = close.focus(&self.close).draw(closes, window, cx);
        let name = reader::name(&self.name).flex_1();
        reader::bar(close, name, self.actions(window, cx), cx)
    }

    fn actions(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let pages = self.pages()?.read(cx);
        let (total, scale) = (pages.count(), pages.scale());
        let (is_smallest, is_biggest) = (pages.is_smallest(), pages.is_biggest());
        let has_contents = !pages.contents().is_empty();
        let smaller = Tool::new("zoom-out", icon::MINUS, cx.t("media.pdf.zoomOut"));
        let bigger = Tool::new("zoom-in", icon::PLUS, cx.t("media.pdf.zoomIn"));
        let (less, more) = (
            cx.listener(|this, _: &ClickEvent, _, cx| this.step_zoom(1. / 1.2, cx)),
            cx.listener(|this, _: &ClickEvent, _, cx| this.step_zoom(1.2, cx)),
        );
        let zoom = div()
            .flex()
            .items_center()
            .child(smaller.disabled(is_smallest).draw(less, window, cx))
            .child(self.zooms(scale, window, cx))
            .child(bigger.disabled(is_biggest).draw(more, window, cx));
        let find = Tool::new("find", icon::MAGNIFYING_GLASS, cx.t("media.pdf.find"));
        let finds = cx.listener(|this, _: &ClickEvent, window, cx| match this.find {
            Some(_) => this.close_find(window, cx),
            None => this.open_find(window, cx),
        });
        let find = find.on(self.find.is_some()).draw(finds, window, cx);
        let contents = has_contents.then(|| {
            let press = cx.listener(|this, _: &ClickEvent, _, cx| {
                this.shows_contents = !this.shows_contents;
                cx.notify();
            });
            let tool = Tool::new("contents", icon::LIST_UL, cx.t("media.pdf.contents"));
            tool.on(self.shows_contents).draw(press, window, cx)
        });
        let label = cx.t_with("media.attachment.download", &[("name", &self.name)]);
        let saves = cx.listener(|this, _: &ClickEvent, _, cx| {
            if let Some(file) = this.file.clone() {
                let failed = cx.t("media.save.failed");
                picture_menu::write(file, &this.name, failed, cx).detach();
            }
        });
        let save = Tool::new("save-pdf", icon::DOWNLOAD, label).draw(saves, window, cx);
        Some(
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(2.))
                .child(self.number(total, window, cx))
                .child(zoom)
                .child(find)
                .children(contents)
                .child(save),
        )
    }

    fn number(&self, total: usize, window: &Window, cx: &mut Context<Self>) -> Div {
        let colours = cx.colours();
        let label = cx.t_with("media.pdf.pageNumber", &[("total", &total)]);
        self.number.update(cx, |field, _| field.set_label(label));
        let has_it = self.number.focus_handle(cx).is_focused(window);
        // A line of two pixels, one of them outside.
        let around = has_it.then(|| {
            let line = div().absolute().top(px(-2.)).bottom(px(-2.)).left(px(-2.)).right(px(-2.));
            line.rounded(px(RADIUS_SM + 1.)).border_2().border_color(colour(colours.accent))
        });
        let field = div()
            .named_as(|| format!("at page {}", self.number.read(cx).editor().text()))
            .relative()
            .w(px(NUMBER.0))
            .h(px(NUMBER.1))
            .border_1()
            .border_color(colour(colours.border_light))
            .rounded(px(RADIUS_SM))
            .bg(colour(colours.bg_base))
            .child(self.number.clone())
            .children(around);
        div().flex().items_center().gap(px(6.)).mr(px(6.)).child(field).child(
            div()
                .font_features(tabular())
                .text_color(colour(colours.fg_muted))
                .child(text(cx.t_with("media.pdf.ofPages", &[("total", &total)]))),
        )
    }

    /// How large it is, and what else it could be.
    fn zooms(&self, scale: f32, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let colours = cx.colours();
        let focus = own_focus("zoom".into(), window, cx).tab_stop(true);
        let place = window
            .use_keyed_state("zoom-place", cx, |_, _| Rc::new(Cell::<Bounds<Pixels>>::default()))
            .read(cx)
            .clone();
        let percent = |scale: f32, cx: &App| {
            cx.t_with("media.percent", &[("percent", &(scale * 100.).round())])
        };
        let (label, shown) = (cx.t("media.pdf.zoom"), percent(scale, cx));
        let named = [
            (Zoom::Auto, cx.t("media.pdf.zoomAuto")),
            (Zoom::Width, cx.t("media.pdf.fitWidth")),
            (Zoom::Page, cx.t("media.pdf.fitPage")),
        ];
        let scales = SCALES.map(|scale| (Zoom::Scale(scale), percent(scale, cx)));
        let all: Vec<_> = named.into_iter().chain(scales).collect();
        // As wide as the widest of them needs, so nothing moves.
        let widest = all.iter().map(|(_, name)| width(name.clone(), window)).max();
        let (this, at, called) = (cx.weak_entity(), place.clone(), label.clone());
        let opens = Rc::new(move |window: &mut Window, cx: &mut App| {
            let entries = all.iter().map(|(zoom, name)| {
                let (this, zoom) = (this.clone(), *zoom);
                menu::Entry::from(Item::new(name.clone()).on_pick(move |_, cx| {
                    let _ = this.update(cx, |this, cx| this.set_zoom(zoom, cx));
                }))
            });
            let entries: Vec<_> = entries.collect();
            menu::open(called.clone(), at.get(), entries, window, cx);
        });
        let by_key = opens.clone();
        let front = colour(colours.fg);
        let arrow = canvas(
            |_, _, _| {},
            move |bounds: Bounds<Pixels>, (), window, _| {
                let at = |x: f32, y: f32| bounds.origin + point(px(x), px(y));
                let mut arrow = PathBuilder::stroke(px(1.5));
                arrow.move_to(at(1., 1.));
                arrow.line_to(at(5., 5.));
                arrow.line_to(at(9., 1.));
                if let Ok(arrow) = arrow.build() {
                    window.paint_path(arrow, front);
                }
            },
        );
        div()
            .id("zoom")
            .named_as(|| format!("zoom {shown}"))
            .role(Role::ComboBox)
            .aria_label(format!("{label}: {shown}"))
            .tooltip(tip(label))
            .track_focus(&focus)
            .relative()
            .h(px(32.))
            .min_w((widest.unwrap_or_default() + px(30.)).max(px(72.)).ceil())
            .px(px(7.))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(6.))
            .border_1()
            .border_color(colour(colours.border_light))
            .rounded(px(RADIUS_SM))
            .bg(colour(colours.bg_base))
            .font_features(tabular())
            .cursor_pointer()
            .on_click(move |_, window, cx| opens(window, cx))
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if matches!(event.keystroke.key.as_str(), "up" | "down") {
                    cx.stop_propagation();
                    by_key(window, cx);
                }
            })
            .child(placed(&place))
            .child(text(shown))
            .child(arrow.flex_none().w(px(10.)).h(px(6.)))
            .children(ring(&focus, RADIUS_SM, 1., window, cx))
    }

    pub(super) fn find_bar(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let (find, pages) = (self.find.as_ref()?, self.pages()?.read(cx));
        let colours = cx.colours();
        let is_empty = find.field.read(cx).editor().text().is_empty();
        let words = match pages.found() {
            _ if is_empty || find.waiting.is_some() => SharedString::default(),
            Found::Unknown => SharedString::default(),
            Found::Nothing => cx.t("media.pdf.noMatches"),
            Found::At { current, count } => {
                cx.t_count("media.pdf.matchOf", count as u64, &[("current", &current)])
            }
        };
        let status = div()
            .id("find-status")
            .named_as(|| format!("found {words}"))
            .role(Role::Status)
            .aria_label(words.clone())
            .flex_none()
            .font_features(tabular())
            .text_size(px(13.))
            .text_color(colour(colours.fg_muted))
            .child(text(words));
        let previous =
            Tool::new("previous-match", icon::CHEVRON_UP, cx.t("media.pdf.previousMatch"));
        let next = Tool::new("next-match", icon::CHEVRON_DOWN, cx.t("media.pdf.nextMatch"));
        let close = Tool::new("close-find", icon::XMARK, cx.t("media.pdf.closeFind"));
        let (back, on, closes) = (
            cx.listener(|this, _: &ClickEvent, _, cx| this.find_next(true, cx)),
            cx.listener(|this, _: &ClickEvent, _, cx| this.find_next(false, cx)),
            cx.listener(|this, _: &ClickEvent, window, cx| this.close_find(window, cx)),
        );
        let empty = (!is_empty).then(|| {
            div()
                .id("empty-find")
                .role(Role::Button)
                .aria_label(cx.t("settings.nav.clearSearch"))
                .flex_none()
                .w(px(32.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                // Whoever searches goes on.
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    if let Some(find) = &this.find {
                        find.field.update(cx, |field, cx| field.empty(cx));
                    }
                }))
                .child(icon(icon::XMARK).size(px(12.)).text_color(colour(colours.fg)))
                .named("empty-find")
        });
        let field = field_with(&find.field, empty, window, cx).named("find-field");
        Some(
            div()
                .flex_none()
                .w_full()
                .h(px(FIND))
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(8.))
                .border_b_1()
                .border_color(colour(colours.border_light))
                .bg(colour(colours.bg_elevated))
                .child(div().flex_1().min_w_0().max_w(px(reader::CONTENTS)).child(field))
                .child(status)
                .child(previous.disabled(is_empty).draw(back, window, cx))
                .child(next.disabled(is_empty).draw(on, window, cx))
                .child(close.draw(closes, window, cx)),
        )
    }

    pub(super) fn contents(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let contents = self.pages()?.read(cx).contents().clone();
        if !self.shows_contents || contents.is_empty() {
            return None;
        }
        let mut rows = Vec::new();
        self.headings(&contents, 0, &mut rows, window, cx);
        let closes = cx.listener(|this, _: &ClickEvent, _, cx| {
            this.shows_contents = false;
            cx.notify();
        });
        let words = ("media.pdf.contents", "media.pdf.closeContents");
        Some(reader::contents(words, rows, closes, window, cx))
    }

    fn headings(
        &self,
        all: &[Heading],
        depth: usize,
        rows: &mut Vec<AnyElement>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for heading in all {
            let at = rows.len();
            rows.push(self.heading(heading, at, depth, window, cx));
            self.headings(&heading.under, depth + 1, rows, window, cx);
        }
    }

    fn heading(
        &self,
        heading: &Heading,
        at: usize,
        depth: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // An address on the web isn't a place in it.
        let target = heading.target.clone().filter(|to| matches!(to, Target::Page { .. }));
        let is_unnamed = target.is_some() && heading.title.is_empty();
        let title = if is_unnamed { "—".into() } else { heading.title.clone().into() };
        let press = target.map(|target| {
            cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.shows_contents = false;
                if let Some(pages) = this.pages() {
                    pages.update(cx, |pages, cx| pages.follow_to(&target, cx));
                }
                cx.notify();
            })
        });
        Entry { at, depth, title, is_current: false }.draw(press, window, cx)
    }
}
