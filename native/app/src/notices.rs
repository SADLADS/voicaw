//! What somebody ought to know about their account, once they're in (`RecoveryPrompt.jsx`, `TwoFactorAlert.jsx`).

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, Context, Entity, FontWeight, Render, Role, SharedString, Window,
    deferred, div, prelude::*, px, relative,
};
use voicaw_client::account::{self, Account};
use voicaw_client::pages::Route;
use voicaw_client::theme::TEXT_MD;

use crate::assets::icon;
use crate::button::{Button, Size, close};
use crate::look::Looks;
use crate::named::Named;
use crate::pages;
use crate::session::{Sessions, State};
use crate::ui::{colour, ease_out, falls, icon, text};

fn who(sessions: &Entity<Sessions>, cx: &App) -> Option<Account> {
    let State::LoggedIn(account) = sessions.read(cx).state() else { return None };
    Some(account.clone())
}

/// On top of a page: there's no way back in if they forget their password. Dismissed, it's gone from this device.
pub struct NoRecoveryCode(Entity<Sessions>);

impl NoRecoveryCode {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let sessions = Sessions::of(cx);
        cx.observe(&sessions, |_, _, cx| cx.notify()).detach();
        Self(sessions)
    }
}

impl Render for NoRecoveryCode {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let account = who(&self.0, cx).filter(|account| {
            !account.has_recovery_code && cx.settings().no_code_dismissed != Some(account.id)
        });
        let Some(Account { id, .. }) = account else { return div() };
        let set_up = Button::new("set-up", cx.t("settings.recoveryPrompt.setUp"))
            .size(Size::Line)
            .called("set-up")
            .on_press(|_, _, cx| pages::go(Route::Settings, cx));
        let dismiss = close(
            "dismiss",
            cx.t("settings.dismiss"),
            24.,
            move |_, _, cx| cx.change_settings(|settings| settings.no_code_dismissed = Some(id)),
            window,
            cx,
        );
        let colours = cx.colours();
        let line = div()
            .id("no-recovery-code")
            .role(Role::Region)
            .aria_label(cx.t("settings.recoveryCode.title"))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .py(px(8.))
            .pl(px(16.))
            .pr(px(12.))
            .bg(colour(colours.bg_base))
            .border_b_1()
            .border_color(colour(colours.border_dark))
            .text_color(colour(colours.fg_muted))
            .text_size(px(TEXT_MD))
            .child(div().min_w_0().child(text(cx.t("settings.recoveryPrompt.text"))))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(set_up)
                    .child(dismiss.named("dismiss-code")),
            );
        div().flex_none().named("no-code").child(line)
    }
}

/// Over everything: whoever typed wrong two-factor codes knew the password. On every device until it's dismissed on one.
pub struct WrongCodes(Entity<Sessions>);

impl WrongCodes {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let sessions = Sessions::of(cx);
        cx.observe(&sessions, |_, _, cx| cx.notify()).detach();
        Self(sessions)
    }

    fn dismiss(&self, cx: &mut Context<Self>) {
        self.0.update(cx, |sessions, cx| {
            sessions.change_account(|account| account.two_factor_failures = 0, cx);
            if let Some(server) = sessions.server().cloned() {
                // If it isn't told it's shown again the next time, which does no harm.
                let telling = async move { drop(account::saw_two_factor_failures(&server).await) };
                cx.background_spawn(telling).detach();
            }
        });
    }
}

impl Render for WrongCodes {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let count = who(&self.0, cx).map_or(0, |account| account.two_factor_failures);
        if count == 0 {
            return div();
        }
        let title = cx.t("app.twoFactorAlert.title");
        let words: SharedString = cx.t_count("app.twoFactorAlert.text", count, &[]);
        let change = Button::new("change-password", cx.t("app.twoFactorAlert.changePassword"))
            .size(Size::Notice)
            .called("change-password")
            .on_press(cx.listener(|this, _, _, cx| {
                this.dismiss(cx);
                pages::go(Route::Settings, cx);
            }));
        let dismiss = close(
            "dismiss",
            cx.t("settings.dismiss"),
            28.,
            cx.listener(|this, _, _, cx| this.dismiss(cx)),
            window,
            cx,
        );
        let colours = cx.colours();
        let sign = div()
            .flex_none()
            .size(px(36.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(colour(colours.accent_soft))
            .child(icon(icon::TRIANGLE_EXCLAMATION).size(px(15.)).text_color(colour(colours.fg)));
        let said = div()
            .flex_1()
            .min_w_0()
            .line_height(relative(1.3))
            .child(
                div().text_size(px(14.)).font_weight(FontWeight::BOLD).child(text(title.clone())),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(colour(colours.fg_muted))
                    .child(text(words.clone())),
            );
        let comes = Animation::new(Duration::from_millis(250)).with_easing(ease_out);
        let notice = div()
            .id("wrong-codes")
            .role(Role::Alert)
            .aria_label(title)
            .aria_description(words)
            .occlude()
            .relative()
            .w_full()
            .max_w(px(460.))
            .flex()
            .items_center()
            .gap(px(12.))
            .py(px(10.))
            .pl(px(12.))
            .pr(px(10.))
            .border_1()
            .border_color(colour(colours.border_dark))
            .rounded(px(14.))
            .bg(colour(colours.bg_elevated))
            .shadow(vec![falls(colours.shadow, 10., 30.)])
            .text_color(colour(colours.fg))
            .child(sign)
            .child(said)
            .child(change)
            .child(dismiss.ml(px(-4.)).named("dismiss-codes"))
            .named("wrong-codes")
            .with_animation("comes", comes, |it, at| it.opacity(at).top(px(-12. * (1. - at))));
        let place = div().absolute().top(px(10.)).left(px(10.)).right(px(10.));
        place.child(deferred(div().flex().justify_center().child(notice)).with_priority(2))
    }
}
