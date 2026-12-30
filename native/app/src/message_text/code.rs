//! A block of code: its colours (`atom-one-dark.css`, and `hljs-light.css` on light), the button that copies it, and
//! scrolling to the side.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, ClipboardItem, Context, FontWeight, Pixels, Role, ScrollHandle, Stateful, Task,
    Window, div, prelude::*, px, relative,
};
use voicaw_client::highlight::{Run, highlight};
use voicaw_client::theme::{Colour, Colours, Theme};

use super::{MessageText, lines::Line};
use crate::assets::{code_font, icon};
use crate::button::{own_focus, ring};
use crate::look::Looks;
use crate::named::Named;
use crate::rich_text::{self, Paragraph, RichText};
use crate::scroll::sideways;
use crate::ui::{colour, icon, tip};

/// Of the text around it, and how high its lines are.
const SIZE: f32 = 0.875;
const LINE_HEIGHT: f32 = 1.6;
const RADIUS: f32 = 4.;
/// How long the button says what came of it.
const SAYS_FOR: Duration = Duration::from_secs(2);

/// One of a message's, whatever it looks like now.
pub struct Code {
    pub language: Option<String>,
    pub text: String,
    size: Pixels,
    /// Once they're worked out.
    runs: Option<Vec<Run>>,
    scroll: ScrollHandle,
    copied: Option<Task<()>>,
}

impl Code {
    /// `around`: how large the text around it is.
    pub fn new(language: Option<String>, text: String, around: Pixels) -> Self {
        let size = around * SIZE;
        Self { language, text, size, runs: None, scroll: ScrollHandle::new(), copied: None }
    }

    /// Its lines, and what's behind them if that's not as any block's.
    pub fn made(&self, theme: Theme) -> (Vec<Rc<Paragraph>>, Option<Colour>) {
        let shades = self.language.is_some().then(|| Shades::of(theme));
        let front = shades.map_or(theme.colours().fg, |shades| shades.front);
        let plain =
            rich_text::Look { code: true, ..rich_text::Look::plain(self.size, colour(front)) };
        let mut lines = vec![(String::new(), Vec::new())];
        let whole = [Run { text: self.text.clone(), scopes: Vec::new() }];
        for run in self.runs.as_deref().unwrap_or(&whole) {
            let look = shades.map_or(plain, |shades| shades.look(&run.scopes, plain));
            for (index, part) in run.text.split('\n').enumerate() {
                if index > 0 {
                    lines.push((String::new(), Vec::new()));
                }
                if let Some((line, looks)) = lines.last_mut() {
                    line.push_str(part);
                    looks.push((line.len(), look));
                }
            }
        }
        let made = lines.into_iter().map(|(line, looks)| {
            let line = Paragraph::new(line.into(), plain, looks, vec![], self.size * LINE_HEIGHT);
            Rc::new(line.in_one_row())
        });
        (made.collect(), shades.map(|shades| shades.behind))
    }
}

/// highlight.js's two themes.
struct Shades {
    front: Colour,
    behind: Colour,
    comment: Colour,
    keyword: Colour,
    name: Colour,
    literal: Colour,
    string: Colour,
    number: Colour,
    title: Colour,
    built_in: Colour,
}

static ON_DARK: Shades = Shades {
    front: Colour(0xabb2_bfff),
    behind: Colour(0x282c_34ff),
    comment: Colour(0x5c63_70ff),
    keyword: Colour(0xc678_ddff),
    name: Colour(0xe06c_75ff),
    literal: Colour(0x56b6_c2ff),
    string: Colour(0x98c3_79ff),
    number: Colour(0xd19a_66ff),
    title: Colour(0x61ae_eeff),
    built_in: Colour(0xe6c0_7bff),
};

static ON_LIGHT: Shades = Shades {
    front: Colour(0x383a_42ff),
    behind: Colour(0xfafa_faff),
    comment: Colour(0xa0a1_a7ff),
    keyword: Colour(0xa626_a4ff),
    name: Colour(0xe456_49ff),
    literal: Colour(0x0184_bbff),
    string: Colour(0x50a1_4fff),
    number: Colour(0x9868_01ff),
    title: Colour(0x4078_f2ff),
    built_in: Colour(0xc184_01ff),
};

impl Shades {
    fn of(theme: Theme) -> &'static Self {
        if theme.is_light() { &ON_LIGHT } else { &ON_DARK }
    }

    /// `scopes`: from the outermost. One that says nothing about a thing leaves it as it was around it.
    fn look(&self, scopes: &[&str], plain: rich_text::Look) -> rich_text::Look {
        let mut look = plain;
        for (depth, scope) in scopes.iter().enumerate() {
            let mut names = scope.split('.');
            let shade = match names.next().unwrap_or_default() {
                "comment" | "quote" => {
                    look.italic = true;
                    self.comment
                }
                "doctag" | "keyword" | "formula" => self.keyword,
                "section" | "name" | "selector-tag" | "deletion" | "subst" => self.name,
                "literal" => self.literal,
                "string" | "regexp" | "addition" | "attribute" => self.string,
                "attr" | "variable" | "template-variable" | "type" | "selector-class"
                | "selector-attr" | "selector-pseudo" | "number" => self.number,
                "title" if names.next() == Some("class") || scopes[..depth].contains(&"class") => {
                    self.built_in
                }
                "link" => {
                    look.underline = true;
                    self.title
                }
                "symbol" | "bullet" | "meta" | "selector-id" | "title" => self.title,
                "built_in" => self.built_in,
                "emphasis" => {
                    look.italic = true;
                    continue;
                }
                "strong" => {
                    look.weight = FontWeight::BOLD;
                    continue;
                }
                _ => continue,
            };
            look.colour = colour(shade);
        }
        look
    }
}

impl MessageText {
    /// Works out the colours of its code beside everything else: until then it's in one.
    pub(super) fn colour_code(&mut self, cx: &mut Context<Self>) {
        let codes = self.codes.iter().map(|code| Some((code.language.clone()?, code.text.clone())));
        let codes: Vec<_> = codes.collect();
        if codes.iter().all(Option::is_none) {
            return;
        }
        let work = cx.background_spawn(async move {
            let run = |(language, text): (String, String)| highlight(&language, &text);
            codes.into_iter().map(|code| code.and_then(run)).collect::<Vec<_>>()
        });
        self.colouring = Some(cx.spawn(async move |this, cx| {
            let all = work.await;
            // It may be gone.
            drop(this.update(cx, |this, cx| {
                for (code, runs) in this.codes.iter_mut().zip(all) {
                    code.runs = runs;
                }
                this.changed(cx);
            }));
        }));
    }

    pub(super) fn code(
        &self,
        number: usize,
        lines: &[Rc<Paragraph>],
        behind: Option<Colour>,
        (first, all): (usize, &[Line]),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colours = cx.colours();
        let Some(code) = self.codes.get(number) else { return div().into_any_element() };
        let lines = lines.iter().enumerate().map(|(index, line)| {
            self.line(first + index, all, RichText::new(line.clone(), vec![]), true, cx)
        });
        let lines = lines.collect::<Vec<_>>();
        let lines = div()
            .flex_none()
            .flex()
            .flex_col()
            .items_start()
            .py(px(8.))
            .pl(px(8.))
            .pr(px(40.))
            .children(lines);
        let seen = div().id(("lines", number)).flex().child(lines);
        let button = self.copy_button(number, code.copied.is_some(), colours, window, cx);
        let group = ("code", number);
        let inside = sideways(("code-scroll", number), &code.scroll, seen, window, cx);
        div()
            .id(group)
            .group(format!("code-{number}"))
            .role(Role::Code)
            .aria_label(code.text.clone())
            .relative()
            .max_w(relative(0.9))
            .border_1()
            .border_color(colour(colours.border_dark))
            .rounded(px(RADIUS))
            .bg(colour(behind.unwrap_or(colours.bg_base)))
            .font_family(code_font(cx))
            .child(inside)
            .child(div().absolute().top(px(4.)).right(px(4.)).child(button))
            .into_any_element()
    }

    /// Seen when the pointer's on the block, or the keyboard at it.
    fn copy_button(
        &self,
        number: usize,
        is_copied: bool,
        colours: &'static Colours,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<gpui::Div> {
        let label = if is_copied { cx.t("common.copied") } else { cx.t("chat.message.copyCode") };
        let shade = colour(if is_copied { colours.online } else { colours.fg_muted });
        let focus = own_focus(("copy-focus", number).into(), window, cx).tab_stop(true);
        let is_seen = is_copied || (focus.is_focused(window) && window.last_input_was_keyboard());
        let under = if is_copied { shade } else { colour(colours.fg) };
        let sign = icon(if is_copied { icon::CHECK } else { icon::COPY })
            .size(px(14.))
            .text_color(shade)
            .group_hover(format!("copy-{number}"), |it| it.text_color(under));
        div()
            .id(("copy", number))
            .group(format!("copy-{number}"))
            .role(Role::Button)
            .aria_label(label.clone())
            .track_focus(&focus)
            .size(px(28.))
            .flex()
            .items_center()
            .justify_center()
            .border_1()
            .border_color(colour(colours.border_dark))
            .rounded(px(RADIUS))
            .bg(colour(colours.bg_elevated))
            .when(!is_seen, |it| {
                it.opacity(0.).group_hover(format!("code-{number}"), |it| it.opacity(1.))
            })
            .hover(|it| it.bg(colour(colours.bg_elevated_hover)).opacity(1.))
            .cursor_pointer()
            .tooltip(tip(label))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.copy_code(number, cx);
            }))
            .child(sign)
            .children(ring(&focus, RADIUS, 1., window, cx))
            .named("copy-code")
    }

    fn copy_code(&mut self, number: usize, cx: &mut Context<Self>) {
        let Some(code) = self.codes.get_mut(number) else { return };
        cx.write_to_clipboard(ClipboardItem::new_string(code.text.clone()));
        code.copied = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAYS_FOR).await;
            drop(this.update(cx, |this, cx| {
                if let Some(code) = this.codes.get_mut(number) {
                    code.copied = None;
                }
                cx.notify();
            }));
        }));
        cx.notify();
    }
}
