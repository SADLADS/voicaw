//! A link of the guild's own, that never ends. Only its owner chooses it; others who manage the guild see it.

use gpui::{ClipboardItem, Context, Div, Entity, Render, Window, div, prelude::*, px};
use voicaw_client::guilds::{LONGEST_VANITY_CODE, Vanity, ask_vanity, set_vanity};

use super::{Asked, Came, about, ask, heading, until_there};
use crate::assets::code_font;
use crate::button::{Button, Kind, Size};
use crate::form_dialog::{hint, small};
use crate::guild_dialogs::{field, row};
use crate::look::Looks;
use crate::message_box::{BoxEvent, MessageBox};
use crate::named::Named;
use crate::session::Sessions;
use crate::ui::{colour, text};

pub(super) struct OwnLink {
    guild: i64,
    now: Asked<Vanity>,
    code: Entity<MessageBox>,
    came: Came,
    is_copied: bool,
}

impl OwnLink {
    pub fn new(guild: i64, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (label, says) = (link("", cx), cx.t("guildAdmin.guildSettings.vanity.placeholder"));
        let code = field(Some(LONGEST_VANITY_CODE), label.into(), says, window, cx);
        cx.observe(&code, |_, _, cx| cx.notify()).detach();
        cx.subscribe_in(&code, window, |this, _, event, window, cx| {
            if matches!(event, BoxEvent::Submitted) {
                this.save(window, cx);
            }
        })
        .detach();
        let this = Self { guild, now: None, code, came: Came::default(), is_copied: false };
        this.take(async move |server| ask_vanity(&server, guild).await, None, window, cx);
        this
    }

    /// Asks for it, or for another; `done` is said once it's there.
    fn take<F: Future<Output = Result<Vanity, voicaw_client::server::Failure>> + 'static>(
        &self,
        how: impl FnOnce(voicaw_client::server::Server) -> F,
        done: Option<&'static str>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let window = window.window_handle();
        let take = move |this: &mut Self, answer: Result<Vanity, _>, cx: &mut Context<Self>| {
            match answer {
                Ok(vanity) => {
                    let code = vanity.code.clone().unwrap_or_default();
                    this.now = Some(Ok(vanity));
                    this.came = Came(done.map(|done| Ok(cx.t(done))));
                    let field = this.code.clone();
                    cx.defer(move |cx| {
                        // Fails when the window's closed.
                        let _ = window.update(cx, |_, window, cx| {
                            field.update(cx, |field, cx| {
                                field.edit(window, cx, |editor| {
                                    editor.select_all();
                                    editor.type_text(&code);
                                });
                            });
                        });
                    });
                }
                Err(why) if this.now.is_none() => this.now = Some(Err(why)),
                Err(why) => this.came = Came(Some(Err(why))),
            }
        };
        ask(how, take, cx);
    }

    /// What's typed, if it's another one.
    fn typed(&self, cx: &Context<Self>) -> Option<String> {
        let typed = self.code.read(cx).editor().text().trim().to_lowercase();
        let Some(Ok(now)) = &self.now else { return None };
        (!typed.is_empty() && now.code.as_ref() != Some(&typed)).then_some(typed)
    }

    fn save(&mut self, window: &Window, cx: &mut Context<Self>) {
        if let Some(code) = self.typed(cx) {
            self.change(Some(code), "guildAdmin.guildSettings.saved", window, cx);
        }
    }

    fn change(
        &mut self,
        to: Option<String>,
        done: &'static str,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        (self.came, self.is_copied) = (Came::default(), false);
        let guild = self.guild;
        let set = async move |server| set_vanity(&server, guild, to.as_deref()).await;
        self.take(set, Some(done), window, cx);
        cx.notify();
    }

    fn there(&self, vanity: &Vanity, is_owner: bool, cx: &mut Context<Self>) -> Option<Div> {
        let link = link(vanity.code.as_ref()?, cx);
        let uses = cx.t_count("guildAdmin.guildSettings.vanity.uses", vanity.uses, &[]);
        let says = cx.t(if self.is_copied { "common.copied" } else { "common.copy" });
        let (copied, shown) = (link.clone(), link);
        let copy = Button::new("copy-own-link", says).kind(Kind::Secondary).size(Size::Small);
        let copy = copy.called("copy-own-link").on_press(cx.listener(move |this, _, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
            this.is_copied = true;
            cx.notify();
        }));
        let remove = is_owner.then(|| {
            Button::new("no-own-link", cx.t("guildAdmin.guildSettings.vanity.remove"))
                .kind(Kind::DangerLine)
                .size(Size::Small)
                .called("no-own-link")
                .on_press(cx.listener(|this, _, window, cx| {
                    this.change(None, "guildAdmin.guildSettings.vanity.removed", window, cx);
                }))
        });
        let shown = div().named("own-link").min_w_0().font_family(code_font(cx)).child(text(shown));
        let all = div().flex().flex_wrap().items_center().gap(px(8.)).mt(px(8.)).child(shown);
        Some(all.child(small(uses, cx).my(px(4.))).child(copy).children(remove))
    }
}

fn link(code: &str, cx: &mut gpui::App) -> String {
    let sessions = Sessions::of(cx);
    let server = sessions.read(cx).server();
    server.map_or_else(String::new, |server| server.place().invite_link(code))
}

impl Render for OwnLink {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_owner = about(self.guild, cx).is_some_and(|(guild, _, me)| guild.owner == me);
        let now = until_there(&self.now, cx).cloned();
        let inside = match now {
            Err(instead) => vec![instead],
            Ok(vanity) => {
                let form = if is_owner {
                    let save = Button::new("save-own-link", cx.t("common.save"))
                        .size(Size::Small)
                        .called("save-own-link")
                        .disabled(self.typed(cx).is_none())
                        .on_press(cx.listener(|this, _, window, cx| this.save(window, cx)));
                    let start = div()
                        .mt(px(12.))
                        .mb(px(6.))
                        .text_size(px(13.))
                        .line_height(px(19.5))
                        .font_family(code_font(cx))
                        .text_color(colour(cx.colours().fg_muted))
                        .child(text(link("", cx)));
                    let row = row(&self.code, "own-code", save, window, cx);
                    Some(div().mb(px(12.)).child(start).child(row).into_any_element())
                } else {
                    let none = "guildAdmin.guildSettings.vanity.none";
                    vanity.code.is_none().then(|| hint(cx.t(none), cx))
                };
                let there = self.there(&vanity, is_owner, cx).map(Div::into_any_element);
                form.into_iter().chain(there).collect()
            }
        };
        div()
            .mb(px(20.))
            .child(heading(cx.t("guildAdmin.guildSettings.vanity.title")))
            .child(hint(cx.t("guildAdmin.guildSettings.vanity.hint"), cx))
            .children(inside)
            .children(self.came.draw(cx))
    }
}
