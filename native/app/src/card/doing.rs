//! What somebody does, on their card (`Activities.jsx`).

use gpui::{
    AnyElement, Context, Div, FontWeight, Hsla, ObjectFit, Role, SharedString, div, img,
    prelude::*, px, relative,
};
use voicaw_client::directory::Activity;
use voicaw_client::guilds::Stream;
use voicaw_client::pages::Route;
use voicaw_client::theme::TEXT_MD;

use super::{Card, HINT, label, section};
use crate::assets::icon;
use crate::button::{Button, Kind, Size};
use crate::clock::now;
use crate::look::Looks;
use crate::pages::go;
use crate::pictures::{Small, small};
use crate::presence::sign_of_doing;
use crate::session::Sessions;
use crate::ui::{colour, icon, text, tip};

const PICTURE: f32 = 60.;
const SIGN: f32 = 26.;

/// Where there's no picture.
fn no_picture(path: Option<&'static str>, shade: Hsla, behind: Hsla) -> AnyElement {
    let sign =
        path.map(|path| icon(path).size(px(SIGN * icon::wide(path).max(1.))).text_color(shade));
    div()
        .size(px(PICTURE))
        .rounded(px(8.))
        .flex()
        .items_center()
        .justify_center()
        .bg(behind)
        .children(sign)
        .into_any_element()
}

impl Card {
    pub(super) fn has_times(&self, cx: &gpui::App) -> bool {
        let super::Who::Person { id, .. } = self.who else { return false };
        let directory = self.home.read(cx).directory();
        directory.activities(id).iter().any(|it| it.start.is_some() || it.end.is_some())
    }

    pub(super) fn doing(&self, person: i64, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let sessions = Sessions::of(cx);
        let api = sessions.read(cx).server().map(|server| server.place().api().clone());
        let home = self.home.read(cx);
        let stream = home.guilds().stream_of(person).cloned();
        let all = home.directory().activities(person).to_vec();
        let guild = stream.as_ref().and_then(|it| {
            home.guilds().guild(it.guild).map(|guild| SharedString::from(guild.name.clone()))
        });
        let stream = stream.map(|it| Self::stream(&it, guild, cx).into_any_element());
        let all = all.iter().enumerate().map(|(at, one)| {
            let address = one
                .image
                .as_ref()
                .and_then(|image| api.as_ref()?.join(&format!("activity-images/{image}")).ok());
            Self::activity(at, one, address.map(String::from), cx).into_any_element()
        });
        stream.into_iter().chain(all).collect()
    }

    fn body(heading: SharedString, picture: Div, words: Div, cx: &gpui::App) -> Div {
        let words = words
            .flex_1()
            .min_w_0()
            .text_size(px(HINT))
            .line_height(relative(1.35))
            .text_color(colour(cx.colours().fg_muted));
        let body = div().flex().items_center().gap(px(10.)).child(picture).child(words);
        section(cx).child(label(heading, cx)).child(body)
    }

    fn called(name: SharedString, cx: &gpui::App) -> Div {
        div()
            .text_color(colour(cx.colours().fg))
            .font_weight(FontWeight::SEMIBOLD)
            .child(text(name))
    }

    fn stream(it: &Stream, guild: Option<SharedString>, cx: &gpui::App) -> Div {
        let colours = cx.colours();
        let (live, behind) = (colour(colours.danger), colour(colours.bg_subtle));
        let sign = no_picture(Some(icon::TOWER_BROADCAST), live, behind);
        let name = match it.channel_name.as_str() {
            "" => cx.t("activities.unknownChannel"),
            name => name.to_owned().into(),
        };
        let to = Route::guild(it.guild, Some(it.channel));
        let link = Button::new("go-to-stream", cx.t("activities.goToChannel"))
            .kind(Kind::UnderlinedLink)
            .size(Size::Bare)
            .called("go-to-stream")
            .on_press(move |_, _, cx| go(to.clone(), cx));
        let words = div()
            .child(Self::called(name, cx))
            .children(guild.map(|guild| div().child(text(guild))))
            .child(div().flex().child(link));
        Self::body(cx.t("activities.headingStreaming"), div().flex_none().child(sign), words, cx)
    }

    fn activity(at: usize, it: &Activity, picture: Option<String>, cx: &gpui::App) -> Div {
        let Some(heading) = it.heading() else {
            let words = it.state.clone().unwrap_or_default();
            let words = div().text_size(px(TEXT_MD)).line_height(relative(1.5)).child(text(words));
            return section(cx).child(words);
        };
        let language = cx.language();
        let sign = sign_of_doing(it.kind);
        let (muted, behind) = (colour(cx.colours().fg_muted), colour(cx.colours().bg_subtle));
        let picture = match picture {
            None => no_picture(sign, muted, behind),
            Some(address) => {
                let picture = img(small(Small::Stored(address), px(PICTURE)))
                    .size(px(PICTURE))
                    .rounded(px(8.))
                    .object_fit(ObjectFit::Cover)
                    .with_fallback(move || no_picture(sign, muted, behind));
                let says = it.image_text.clone().filter(|says| !says.is_empty());
                div()
                    .id(("activity-picture", at))
                    .when_some(says, |it, says| it.tooltip(tip(says)))
                    .child(picture)
                    .into_any_element()
            }
        };
        let picture =
            div().relative().flex_none().child(picture).children(Self::playing(at, it, cx));
        let lines = [
            it.details.clone().filter(|it| !it.is_empty()),
            it.state_and_party(language),
            it.time(now(), language),
        ];
        let words = div()
            .child(Self::called(it.called(language).to_owned().into(), cx))
            .children(lines.into_iter().flatten().map(|line| div().child(text(line))));
        Self::body(cx.t(heading), picture, words, cx)
    }

    /// Whether a player plays, on its picture's corner.
    fn playing(at: usize, it: &Activity, cx: &gpui::App) -> Option<impl IntoElement + use<>> {
        let is_paused = it.small_icon.as_deref()? == "paused";
        let says = match &it.small_text {
            Some(says) => says.clone().into(),
            None if is_paused => cx.t("activities.paused"),
            None => cx.t("activities.playingNow"),
        };
        let colours = cx.colours();
        let path = if is_paused { icon::PAUSE } else { icon::PLAY };
        let sign =
            icon(path).size(px(9. * icon::wide(path))).text_color(colour(colours.bg_elevated));
        Some(
            div()
                .id(("playing", at))
                .absolute()
                .right(px(-5.))
                .bottom(px(-5.))
                .size(px(22.))
                .rounded_full()
                .border(px(3.))
                .border_color(colour(colours.bg_elevated))
                .bg(colour(colours.fg))
                .flex()
                .items_center()
                .justify_center()
                .role(Role::Image)
                .aria_label(says.clone())
                .tooltip(tip(says))
                .child(sign),
        )
    }
}
