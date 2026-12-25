//! A new recovery code, shown once: going on takes saying that it's kept (`RecoveryCodeDisplay.jsx`).

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClipboardItem, Context, Div, FontWeight, HighlightStyle, Render, Role,
    SharedString, StyledText, Task, Window, div, prelude::*, px, relative,
};
use voicaw_client::account::Trouble;
use voicaw_client::encryption::RecoveryCode;

use crate::assets::code_font;
use crate::button::{Button, Size};
use crate::form::Check;
use crate::look::Looks;
use crate::named::Named;
use crate::ui::{TEXT, colour, text};

use super::other_way;

const FILE: &str = "voicaw-recovery-code.txt";

type Done = Rc<dyn Fn(&mut App) -> Task<Result<(), Trouble>>>;
type Skip = Rc<dyn Fn(&mut App)>;

pub struct NewCode {
    code: RecoveryCode,
    username: String,
    /// Why there's a new one.
    intro: Option<SharedString>,
    done: Done,
    /// A way on without it, if it couldn't be stored.
    skip: Option<Skip>,
    is_kept: bool,
    is_copied: bool,
    going_on: Option<Task<()>>,
    trouble: Option<SharedString>,
}

impl NewCode {
    pub fn new(
        code: RecoveryCode,
        username: String,
        intro: Option<SharedString>,
        done: impl Fn(&mut App) -> Task<Result<(), Trouble>> + 'static,
    ) -> Self {
        Self {
            code,
            username,
            intro,
            done: Rc::new(done),
            skip: None,
            is_kept: false,
            is_copied: false,
            going_on: None,
            trouble: None,
        }
    }

    pub fn or_skip(mut self, skip: impl Fn(&mut App) + 'static) -> Self {
        self.skip = Some(Rc::new(skip));
        self
    }

    fn go_on(&mut self, cx: &mut Context<Self>) {
        self.trouble = None;
        let doing = (self.done)(cx);
        self.going_on = Some(cx.spawn(async move |this, cx| {
            let done = doing.await;
            let _ = this.update(cx, |this, cx| {
                this.going_on = None;
                this.trouble = done.err().map(|trouble| trouble.text(cx.language()).into());
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let words = cx.t_with(
            "settings.recoveryCode.fileText",
            &[("username", &self.username), ("code", &self.code.shown().as_str())],
        );
        let home = std::env::home_dir().unwrap_or_default();
        let asking = cx.prompt_for_new_path(&home, Some(FILE));
        cx.spawn(async move |this, cx| {
            let saved = match asking.await {
                Ok(Ok(Some(path))) => {
                    let write = async move { std::fs::write(path, words.as_bytes()).is_ok() };
                    cx.background_spawn(write).await
                }
                // They'd rather not.
                Ok(Ok(None)) => return,
                Ok(Err(_)) | Err(_) => false,
            };
            let _ = this.update(cx, |this, cx| {
                this.trouble = (!saved).then(|| cx.t("media.save.failed"));
                cx.notify();
            });
        })
        .detach();
    }

    fn shown_code(&self, cx: &App) -> AnyElement {
        let colours = cx.colours();
        let shown = self.code.shown();
        let last = shown.split('-').count() - 1;
        // It only breaks between the groups.
        let groups = shown.split('-').enumerate().map(|(at, group)| {
            let group = if at < last { format!("{group}-") } else { group.to_owned() };
            div().flex_none().child(group)
        });
        div()
            .id("code")
            .role(Role::Label)
            .aria_label(format!("{}: {}", cx.t("settings.recoveryCode.title"), *shown))
            .named("code")
            .mb(px(8.))
            .p(px(12.))
            .rounded(px(6.))
            .border_1()
            .border_color(colour(colours.border_light))
            .bg(colour(colours.bg_base))
            .font_family(code_font(cx))
            .text_size(px(TEXT * 1.05))
            .flex()
            .flex_wrap()
            .justify_center()
            .children(groups)
            .into_any_element()
    }
}

/// Words with some of them in bold.
fn explained(cx: &App) -> Div {
    let mut words = String::new();
    let mut bold = Vec::new();
    for piece in cx.language().pieces("settings.recoveryCode.explanation", None, &[]) {
        let start = words.len();
        words.push_str(&piece.text);
        if piece.tag.is_some() {
            let look =
                HighlightStyle { font_weight: Some(FontWeight::BOLD), ..HighlightStyle::default() };
            bold.push((start..words.len(), look));
        }
    }
    div().child(StyledText::new(words).with_highlights(bold))
}

impl Render for NewCode {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_busy = self.going_on.is_some();
        let copied = if self.is_copied { cx.t("common.copied") } else { cx.t("common.copy") };
        let copy = Button::new("copy", copied).size(Size::Small).tall().called("copy").on_press(
            cx.listener(|this, _, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(this.code.shown().to_string()));
                this.is_copied = true;
                cx.notify();
            }),
        );
        let save = Button::new("save", cx.t("settings.recoveryCode.saveAsFile"))
            .size(Size::Small)
            .tall()
            .called("save")
            .on_press(cx.listener(|this, _, _, cx| this.save(cx)));
        let this = cx.weak_entity();
        let kept = Check::new("kept", self.is_kept)
            .words(&cx.t("settings.recoveryCode.savedIt"))
            .on_change(move |is_on, _, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.is_kept = is_on;
                    cx.notify();
                });
            });
        let go_on = if is_busy {
            cx.t("settings.pleaseWait")
        } else {
            cx.t("settings.recoveryCode.continue")
        };
        let go_on = Button::new("go-on", go_on)
            .wide()
            .called("go-on")
            .disabled(!self.is_kept || is_busy)
            .on_press(cx.listener(|this, _, _, cx| this.go_on(cx)));
        let trouble = self.trouble.clone().map(|trouble| {
            let skip = self.skip.clone().map(|skip| {
                other_way("skip", cx.t("settings.recoveryCode.skip"))
                    .on_press(move |_, _, cx| skip(cx))
            });
            let said = div()
                .id("wrong")
                .role(Role::Alert)
                .aria_label(trouble.clone())
                .named("wrong")
                .text_color(colour(cx.colours().danger_text))
                .child(text(trouble));
            div().mt(px(12.)).child(said).child(div().flex().children(skip))
        });
        div()
            .children(self.intro.clone().map(|intro| div().mb(px(16.)).child(text(intro))))
            .child(explained(cx).mb(px(16.)))
            .child(self.shown_code(cx))
            .child(div().mb(px(12.)).flex().justify_center().gap(px(8.)).child(copy).child(save))
            .child(
                div()
                    .mb(px(16.))
                    .text_size(px(12.))
                    .line_height(relative(1.5))
                    .opacity(0.75)
                    .child(text(cx.t("settings.recoveryCode.keepItSafe"))),
            )
            .child(div().mb(px(12.)).child(kept).named("kept"))
            .child(go_on)
            .children(trouble)
    }
}
