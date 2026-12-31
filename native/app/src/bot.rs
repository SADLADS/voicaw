//! What's said with a bot (`BotDm.jsx`). It isn't encrypted, which the page says twice, and it's only text.

use std::rc::Rc;

use gpui::{
    App, Context, Entity, FocusHandle, Focusable, FontWeight, Render, Role, SharedString, Stateful,
    Window, div, prelude::*, px, relative,
};
use voicaw_client::directory::delete_conversation;
use voicaw_client::pages::Route;
use voicaw_client::problem::Problem;
use voicaw_client::server::News;
use voicaw_client::theme::{HEADER_HEIGHT, TEXT_LG};

use crate::assets::icon;
use crate::button::{Button, Kind, Size};
use crate::dialog::{Question, ask};
use crate::directs::bot_tag;
use crate::failed::Failed;
use crate::header_button::{Is, Under, header_button};
use crate::home::Home;
use crate::look::Looks;
use crate::named::Named;
use crate::notices::NoRecoveryCode;
use crate::safety::set_blocked;
use crate::session::Sessions;
use crate::talk::Talk;
use crate::ui::{TEXT, colour, icon, text, tip};

pub struct BotPage {
    home: Entity<Home>,
    sessions: Entity<Sessions>,
    /// The conversation's.
    id: i64,
    talk: Option<Talk>,
    failed: Option<Entity<Failed>>,
    /// How long a message may be.
    longest: usize,
    no_code: Entity<NoRecoveryCode>,
    /// While there's no chat.
    focus: FocusHandle,
}

impl BotPage {
    pub fn new(home: Entity<Home>, id: i64, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let sessions = Sessions::of(cx);
        cx.observe_in(&home, window, |this, _, window, cx| this.look(window, cx)).detach();
        cx.observe_in(&sessions, window, |this, _, window, cx| this.look(window, cx)).detach();
        cx.subscribe(&home, |this, _, news: &Rc<News>, cx| {
            if let Some(talk) = &this.talk {
                talk.hear(news, cx);
            }
        })
        .detach();
        let mut this = Self {
            home,
            sessions,
            id,
            talk: None,
            failed: None,
            longest: 0,
            no_code: cx.new(NoRecoveryCode::new),
            focus: cx.focus_handle(),
        };
        this.look(window, cx);
        this
    }

    /// Which bot it is, and what it's called. None until the conversation's known.
    fn bot(&self, cx: &App) -> Option<(i64, SharedString)> {
        let directory = self.home.read(cx).directory();
        let bot = directory.bot(self.id)?.bot_id;
        Some((bot, directory.name(bot).to_owned().into()))
    }

    fn is_blocked(&self, bot: i64, cx: &App) -> bool {
        self.home.read(cx).directory().is_blocked(bot)
    }

    /// Something's different: which conversations there are, how the bot is, or what this device has.
    fn look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        let (config, home) = (self.sessions.read(cx).shared_config(), self.home.read(cx));
        let Some(chats) = home.chats().map(|opened| opened.chats.clone()) else {
            // Nothing can be kept on this device, so there are no chats either.
            if self.failed.is_none()
                && let Some(trouble) = home.trouble()
            {
                let problem = Problem::chat(trouble, cx.language());
                let title = cx.t("errors.titles.loadMessages");
                self.failed = Some(cx.new(|cx| Failed::pane(problem, window, cx).title(title)));
            }
            return;
        };
        self.failed = None;
        let (longest, name) = (config.longest_message, self.bot(cx).map(|(_, name)| name));
        if self.talk.is_none() || self.longest != longest {
            self.longest = longest;
            let (of, name) = (Route::Bot(self.id), name.clone().unwrap_or_default());
            let chat = chats.bot(self.id);
            self.talk = Talk::new(&self.home, of, chat, name, "chat.botDm.empty", window, cx);
        }
        let Some(talk) = &self.talk else { return };
        talk.set_config(&config);
        let closed = match self.bot(cx) {
            Some((bot, name)) if self.is_blocked(bot, cx) => {
                Some(cx.t_with("chat.blocked.youBlocked", &[("name", &name)]))
            }
            Some(_) => None,
            None => Some(cx.t("common.loading")),
        };
        talk.faces_changed(name.unwrap_or_default(), closed, cx);
    }

    fn ask_to_delete(&self, name: &str, window: &mut Window, cx: &mut App) {
        let id = self.id;
        let question = Question::new(
            cx.t_with("chat.botDm.deleteTitle", &[("name", &name)]),
            cx.t_with("chat.botDm.deleteConfirm", &[("name", &name)]),
            cx.t("common.delete"),
        );
        let delete = move |_: &mut Window, cx: &mut App| {
            Home::ask_there(
                async move |server| delete_conversation(&server, id).await,
                move |home, (), cx| home.deleted(id, cx),
                cx,
            )
        };
        ask(question, delete, window, cx);
    }

    fn header(&self, window: &mut Window, cx: &mut Context<Self>) -> Stateful<gpui::Div> {
        let (colours, bot) = (cx.colours(), self.bot(cx).map(|(_, name)| name));
        let name = bot.clone().unwrap_or_default();
        let tag = bot.as_ref().map(|_| {
            let tag =
                bot_tag(colours, cx).id("bot-tag").tooltip(tip(cx.t("chat.message.botTitle")));
            // A little over the line that the name's on.
            div().flex_none().ml(px(6.)).pb(px(2.)).child(tag)
        });
        let warning = colour(colours.warning);
        let open = icon(icon::LOCK_OPEN).size(px(12.)).text_color(warning);
        let plain = div()
            .id("not-encrypted")
            .named("not-encrypted")
            .tooltip(tip(cx.t("chat.botDm.notEncryptedHint")))
            .flex_none()
            .ml(px(10.))
            .mr_auto()
            .px(px(8.))
            .py(px(1.))
            .flex()
            .items_center()
            .gap(px(3.))
            .border_1()
            .border_color(warning)
            .rounded(px(10.))
            .text_size(px(12.))
            .text_color(warning)
            .child(div().w(px(15.)).flex().justify_center().child(open))
            .child(text(cx.t("chat.botDm.notEncrypted")));
        let bin = bot.map(|name| {
            let (label, under) = (cx.t("chat.botDm.delete"), colour(colours.online));
            let press = cx.listener(move |this, _, window, cx| {
                this.ask_to_delete(&name, window, cx);
            });
            let sign = ("delete-conversation", icon::TRASH);
            header_button(
                sign,
                (label.clone(), label),
                Is::Off,
                Under::Chat(under),
                press,
                window,
                cx,
            )
        });
        div()
            .id("header")
            .named("chat-header")
            .role(Role::Heading)
            .aria_level(4)
            .aria_label(name.clone())
            .flex_none()
            .h(px(HEADER_HEIGHT))
            .pl(px(16.))
            .pr(px(12.))
            .flex()
            .items_center()
            .border_b_1()
            .border_color(colour(colours.border_dark))
            .text_size(px(TEXT_LG))
            .line_height(relative(1.2))
            .font_weight(FontWeight::SEMIBOLD)
            .child(div().min_w_0().truncate().child(text(name)))
            .children(tag)
            .child(plain)
            .children(bin)
    }

    /// Who can read what's written here.
    fn notice(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let (_, name) = self.bot(cx)?;
        let (colours, words) = (cx.colours(), cx.t_with("chat.botDm.notice", &[("name", &name)]));
        let notice = div()
            .id("bot-notice")
            .named("bot-notice")
            .role(Role::Note)
            .aria_label(words.clone())
            .flex_none()
            .px(px(16.))
            .py(px(8.))
            .border_b_1()
            .border_color(colour(colours.border_light))
            .bg(colour(colours.bg_elevated))
            .text_color(colour(colours.fg_muted))
            .text_size(px(13.))
            .child(text(words));
        Some(notice)
    }

    fn unblock(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let (bot, _) = self.bot(cx).filter(|(bot, _)| self.is_blocked(*bot, cx))?;
        let unblock = Button::new("unblock", cx.t("chat.blocked.unblock"));
        let unblock = unblock.kind(Kind::Secondary).size(Size::Small).called("unblock");
        let unblock = unblock.on_press(move |_, _, cx| set_blocked(bot, false, cx).detach());
        Some(div().flex_none().pb(px(12.)).flex().justify_center().child(unblock))
    }
}

impl Focusable for BotPage {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.talk.as_ref().map_or_else(|| self.focus.clone(), |talk| talk.focus_handle(cx))
    }
}

impl Render for BotPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let failed = self.failed.clone().map(IntoElement::into_any_element);
        let inside = self.talk.as_ref().map(|talk| talk.pane().clone().into_any_element());
        div()
            .size_full()
            .flex()
            .flex_col()
            .when(self.talk.is_none(), |it| it.track_focus(&self.focus))
            .bg(colour(cx.colours().bg_subtle))
            .text_size(px(TEXT))
            .line_height(relative(1.5))
            .child(self.header(window, cx))
            .child(self.no_code.clone())
            .children(self.notice(cx))
            .child(div().flex_1().min_h_0().children(failed.or(inside)))
            .children(self.unblock(cx))
    }
}
