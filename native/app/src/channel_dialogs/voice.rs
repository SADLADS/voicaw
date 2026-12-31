//! What only a voice channel has (`guild/VoiceChannelSettings.jsx`).

use std::ops::RangeInclusive;

use gpui::{
    AnyElement, App, Context, Div, FocusHandle, FontWeight, SharedString, Task, Window, div,
    prelude::*, px,
};
use voicaw_client::guilds::{Region, VoiceSettings, ask_regions};
use voicaw_client::theme::TEXT_SM;

use super::{ChannelForm, Dialog};
use crate::choices::Lines;
use crate::form_dialog::small;
use crate::guild_dialogs::label;
use crate::look::Looks;
use crate::messages::kept_picture;
use crate::session::Sessions;
use crate::slider::Slider;
use crate::ui::{colour, text};

/// In thousands of bits a second.
const BITRATES: RangeInclusive<u16> = 8..=384;
/// Voices sound no better with more.
const PLENTY: u32 = 96;
const MOST_PEOPLE: u16 = 99;

pub(super) struct Voice {
    pub settings: VoiceSettings,
    regions: Vec<Region>,
    asking: Option<Task<()>>,
    focus: FocusHandle,
}

impl Voice {
    pub fn new(settings: VoiceSettings, cx: &mut Context<Dialog>) -> Self {
        Self { settings, regions: Vec::new(), asking: None, focus: cx.focus_handle() }
    }

    /// Once. Without an answer there's nothing to choose.
    pub fn ask_regions(&mut self, cx: &mut Context<Dialog>) {
        let Some(server) = Sessions::of(cx).read(cx).server().cloned() else { return };
        self.asking.get_or_insert_with(|| {
            cx.spawn(async move |this, cx| {
                let Ok(regions) = ask_regions(&server).await else { return };
                let _ = this.update(cx, |this, cx| {
                    this.form.voice.regions = regions;
                    cx.notify();
                });
            })
        });
    }

    pub fn parts(&self, cx: &mut Context<Dialog>) -> Div {
        let VoiceSettings { bitrate, user_limit, .. } = self.settings;
        let thousands = (bitrate + 500) / 1000;
        let low = f32::from(*BITRATES.start())..=f32::from(*BITRATES.end());
        let sends = slide(
            "bitrate",
            (cx.t("guildAdmin.channelDialog.voice.bitrate"), low, thousands as f32),
            cx.t_with("guildAdmin.channelDialog.voice.kbps", &[("kbps", &thousands)]),
            |form, to| form.voice.settings.bitrate = u32::from(to) * 1000,
            cx,
        );
        let sends_hint = match thousands > PLENTY {
            true => "guildAdmin.channelDialog.voice.bitrateHighHint",
            false => "guildAdmin.channelDialog.voice.bitrateHint",
        };
        let says = match user_limit {
            0 => cx.t("guildAdmin.channelDialog.voice.noLimit"),
            most => cx.t_count("guildAdmin.channelDialog.voice.users", most, &[]),
        };
        let people = 0. ..=f32::from(MOST_PEOPLE);
        let people = slide(
            "user-limit",
            (cx.t("guildAdmin.channelDialog.voice.userLimit"), people, user_limit as f32),
            says,
            |form, to| form.voice.settings.user_limit = to.into(),
            cx,
        );
        let about = |key: &'static str, cx: &App| small(cx.t(key), cx).mt(px(4.)).mb(px(12.));
        let regions = (self.regions.len() > 1).then(|| {
            let hint = about("guildAdmin.channelDialog.voice.regionHint", cx);
            [self.regions(cx), hint]
        });
        div()
            .mt(px(12.))
            .flex()
            .flex_col()
            .child(sends)
            .child(about(sends_hint, cx))
            .child(people)
            .child(about("guildAdmin.channelDialog.voice.userLimitHint", cx))
            .children(regions.into_iter().flatten())
    }

    fn regions(&self, cx: &mut Context<Dialog>) -> Div {
        let usual = self.regions.iter().find(|it| it.default);
        let automatic = cx.t("guildAdmin.channelDialog.voice.automatic");
        let muted = colour(cx.colours().fg_muted);
        let usual = usual.map(|region| {
            let line = div().ml(px(4.)).flex().items_center().text_size(px(13.)).text_color(muted);
            line.child("(").child(named(region, 13.)).child(")")
        });
        let first = div().flex().items_center().child(text(automatic.clone())).children(usual);
        let mut ids = vec![None];
        let mut options: Vec<(SharedString, AnyElement)> =
            vec![(automatic, first.into_any_element())];
        for region in &self.regions {
            ids.push(Some(region.id));
            options.push((region.name.clone().into(), named(region, 15.).into_any_element()));
        }
        let chosen = ids.iter().position(|id| *id == self.settings.region).unwrap_or_default();
        let choose = cx.listener(move |this, at: &usize, _, cx| {
            this.form.voice.settings.region = ids[*at];
            cx.notify();
        });
        let choose = move |at, window: &mut Window, cx: &mut App| choose(&at, window, cx);
        let legend = cx.t("guildAdmin.channelDialog.voice.region");
        let lines = Lines::new("region", legend.clone(), options, chosen, &self.focus, choose);
        div().flex().flex_col().child(label(legend, cx).mb(px(14.))).child(lines)
    }
}

/// With its flag, which not every system's fonts have. `size`: of the words.
fn named(region: &Region, size: f32) -> Div {
    let flag = region.flag.as_deref().filter(|flag| !flag.is_empty());
    let flag = flag.map(|flag| {
        let picture = kept_picture(flag, px(1.25 * size), &|_| SharedString::default().into());
        div().flex_none().mr(px(6.)).child(picture())
    });
    div().flex().items_center().children(flag).child(text(region.name.clone()))
}

/// A slider under what it's for, with what it says now after it.
fn slide(
    id: &'static str,
    (title, range, now): (SharedString, RangeInclusive<f32>, f32),
    says: SharedString,
    set: fn(&mut ChannelForm, u16),
    cx: &mut Context<Dialog>,
) -> Div {
    let muted = colour(cx.colours().fg_muted);
    let change = cx.listener(move |this, to: &f32, _, cx| {
        // Whole ones only.
        set(&mut this.form, to.round() as u16);
        cx.notify();
    });
    let change = move |to, window: &mut Window, cx: &mut App| change(&to, window, cx);
    let slider = Slider::new(id, title.clone(), range, 1., now, change);
    div()
        .mt(px(8.))
        .flex()
        .flex_col()
        .gap(px(4.))
        .text_size(px(TEXT_SM))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(muted)
        .child(text(title))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(div().flex_1().max_w(px(260.)).child(slider))
                .child(div().min_w(px(3. * TEXT_SM)).child(text(says))),
        )
}
