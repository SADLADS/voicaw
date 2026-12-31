//! All of a channel's threads, under the button in its header: those that go on, then what's archived (`ThreadList.jsx`).

use std::rc::Rc;

use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, Render, Role, ScrollHandle, SharedString,
    Stateful, Subscription, Task, Window, div, prelude::*, px,
};
use voicaw_client::guilds::{Thread, ask_threads};
use voicaw_client::problem::Problem;
use voicaw_client::server::News;

use super::summary::last;
use super::{open, start};
use crate::assets::icon;
use crate::button::{Button, Size, own_focus, ring};
use crate::header_button::{Is, Under, header_button};
use crate::home::Home;
use crate::known::Known;
use crate::look::Looks;
use crate::named::Named;
use crate::session::Sessions;
use crate::talk::Between;
use crate::talk::panel::{Place, failed, head, note, nothing, on_escape, panel, small, title};
use crate::ui::{colour, icon, placed, text};

pub struct ThreadList {
    guild: i64,
    channel: i64,
    known: Rc<Between>,
    open: Option<Open>,
    /// Where the button is, and what's under it.
    button: Place,
    at: Place,
}

struct Open {
    /// None until they've come. The one something was last said in first.
    threads: Option<Vec<Thread>>,
    trouble: Option<SharedString>,
    scroll: ScrollHandle,
    _loading: Task<()>,
    _escape: Subscription,
}

impl ThreadList {
    pub fn new((guild, channel): (i64, i64), known: Rc<Between>, cx: &mut Context<Self>) -> Self {
        if let Some(home) = Home::of(cx) {
            cx.subscribe(&home, |this, _, news: &Rc<News>, cx| this.hear(news, cx)).detach();
        }
        let (button, at) = (Place::default(), Place::default());
        Self { guild, channel, known, open: None, button, at }
    }

    pub fn show(&mut self, cx: &mut Context<Self>) {
        let Some(server) = Sessions::of(cx).read(cx).server().cloned() else { return };
        let channel = self.channel;
        let loading = cx.spawn(async move |this, cx| {
            let came = ask_threads(&server, channel).await;
            // It may have been closed meanwhile.
            let _ = this.update(cx, |this, cx| {
                let Some(open) = &mut this.open else { return };
                match came {
                    Ok(threads) => open.threads = Some(threads),
                    Err(why) => {
                        open.trouble = Some(Problem::server(&why, cx.language()).text.into());
                    }
                }
                cx.notify();
            });
        });
        self.open = Some(Open {
            threads: None,
            trouble: None,
            scroll: ScrollHandle::new(),
            _loading: loading,
            _escape: on_escape(|this: &mut Self, _, cx| this.close(cx), cx),
        });
        cx.notify();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        if self.open.take().is_some() {
            cx.notify();
        }
    }

    fn hear(&mut self, news: &News, cx: &mut Context<Self>) {
        let News::Event { kind, body } = news else { return };
        let Some(threads) = self.open.as_mut().and_then(|open| open.threads.as_mut()) else {
            return;
        };
        match kind.as_str() {
            "guild_thread_update" => {
                let Some(thread) = Thread::told(body) else { return };
                if thread.parent_id != self.channel {
                    return;
                }
                let before = threads.iter().position(|one| one.id == thread.id);
                let joined = before.is_some_and(|at| threads.remove(at).joined);
                threads.insert(0, Thread { joined, ..thread });
            }
            "guild_thread_delete" => {
                threads.retain(|one| Some(one.id) != body["threadId"].as_i64());
            }
            _ => return,
        }
        cx.notify();
    }

    fn heading(words: SharedString, cx: &Context<Self>) -> AnyElement {
        div()
            .mt(px(8.))
            .mx(px(8.))
            .mb(px(4.))
            .text_size(px(12.))
            .line_height(px(14.4))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colour(cx.colours().fg_muted))
            .child(text(words))
            .into_any_element()
    }

    fn row(&self, thread: &Thread, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let (colours, id) = (cx.colours(), thread.id);
        let owner = thread.owner_id.map(|id| self.known.directory.borrow().name(id).to_owned());
        let (name, when) = (owner.unwrap_or_default(), last(thread, cx));
        let says = match thread.joined {
            true => "guilds.threads.list.metaJoined",
            false => "guilds.threads.list.meta",
        };
        let about = cx.t_count(says, thread.message_count, &[("name", &name), ("date", &when)]);
        let behind = colour(colours.bg_hover);
        let press = cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.close(cx);
            let (guild, channel) = (this.guild, this.channel);
            cx.defer(move |cx| open(guild, channel, id, cx));
        });
        window.with_id(("thread", id as u64), |window| {
            let focus = own_focus("row".into(), window, cx).tab_stop(true);
            div()
                .id(("thread", id as u64))
                .named_as(|| format!("listed {id}"))
                .role(Role::Button)
                .aria_label(format!("{}, {about}", thread.name))
                .track_focus(&focus)
                .relative()
                .flex_none()
                .p(px(8.))
                .rounded(px(6.))
                .flex()
                .flex_col()
                .cursor_pointer()
                .hover(move |it| it.bg(behind))
                .on_click(press)
                .child(div().font_weight(FontWeight::SEMIBOLD).child(text(thread.name.clone())))
                .child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(18.))
                        .text_color(colour(colours.fg_muted))
                        .child(text(about)),
                )
                .children(ring(&focus, 6., 0., window, cx))
        })
    }

    fn inside(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(open) = &self.open else { return Vec::new() };
        let mut inside = Vec::new();
        if let Some(why) = &open.trouble {
            inside.push(failed(why, cx).into_any_element());
        }
        let Some(threads) = &open.threads else {
            if open.trouble.is_none() {
                inside.push(note(cx.t("common.loading"), cx).into_any_element());
            }
            return inside;
        };
        if threads.is_empty() {
            let name = self.known.channel_name();
            let none = cx.t_with("guilds.threads.list.empty", &[("name", &name)]);
            let how = match self.known.may().thread {
                true => "guilds.threads.list.emptyHintCreate",
                false => "guilds.threads.list.emptyHint",
            };
            inside.push(nothing("no-threads", none, cx.t(how), cx).into_any_element());
        }
        for (is_archived, says) in
            [(false, "guilds.threads.list.active"), (true, "guilds.threads.archived")]
        {
            let mut those = threads.iter().filter(|one| one.archived == is_archived).peekable();
            if those.peek().is_some() {
                inside.push(Self::heading(cx.t(says), cx));
            }
            for thread in those {
                inside.push(self.row(thread, window, cx).into_any_element());
            }
        }
        inside
    }
}

impl Render for ThreadList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let label = cx.t("guilds.view.threads");
        let toggle = cx.listener(
            |this, _: &ClickEvent, _, cx| {
                if this.open.is_some() { this.close(cx) } else { this.show(cx) }
            },
        );
        let is = if self.open.is_some() { Is::On } else { Is::Off };
        let (sign, says) = (("threads", icon::COMMENTS), (label.clone(), label));
        let button = header_button(sign, says, is, Under::Channel(None), toggle, window, cx);
        let scroll = self.open.as_ref().map(|open| open.scroll.clone());
        let open = scroll.map(|scroll| {
            let inside = self.inside(window, cx);
            let create = self.known.may().thread.then(|| {
                Button::new("create-thread", cx.t("common.create"))
                    .icon(icon::PLUS)
                    .size(Size::Small)
                    .called("create-thread")
                    .on_press(cx.listener(|this, _, window, cx| {
                        this.close(cx);
                        start((this.guild, this.channel), None, window, cx);
                    }))
            });
            let close = cx.listener(|this, _: &ClickEvent, _, cx| this.close(cx));
            let close = small("close-threads", cx.t("common.close"), close, window, cx);
            let sign = icon(icon::COMMENTS).size(px(16. * icon::wide(icon::COMMENTS)));
            let sign = sign.text_color(colour(cx.colours().fg));
            // As wide as every icon's box.
            let sign = div().flex_none().w(px(20.)).flex().justify_center().child(sign);
            let label = cx.t("guilds.threads.list.title");
            let head = head(cx)
                .child(sign)
                .child(title(label.clone()))
                .children(create)
                .child(close.named("close-threads"));
            let this = cx.weak_entity();
            let close = Rc::new(move |_: &mut Window, cx: &mut gpui::App| {
                let _ = this.update(cx, |this, cx| this.close(cx));
            });
            let (at, parts) = ((&self.at, &self.button), (head.into_any_element(), inside));
            panel(("threads-panel", label), at, parts, &scroll, close, window, cx)
        });
        div().relative().child(button).child(placed(&self.button)).children(open)
    }
}
