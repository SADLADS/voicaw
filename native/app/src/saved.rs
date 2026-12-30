//! What was just saved, at the top right for a few seconds, with what can be done with it (`DownloadsPopup.jsx`,
//! `useDesktopDownloads.js`, `electron/downloads.js`).

use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, AppContext, ClickEvent, Context, Div, Entity, FocusHandle,
    FontWeight, Global, Hsla, Render, Role, SharedString, Stateful, Task, Window, div, prelude::*,
    px, relative,
};
use voicaw_client::theme::TEXT_MD;
use voicaw_desktop::files;

use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::look::Looks;
use crate::named::Named;
use crate::ui::{colour, ease_out, falls, icon, text, tip};

const STAYS: Duration = Duration::from_secs(8);
/// The newest.
const MOST: usize = 3;
const COMES: Duration = Duration::from_millis(200);
/// From the title bar.
const ABOVE: f32 = 10.;

struct Saved {
    id: usize,
    path: PathBuf,
    name: SharedString,
    folder: SharedString,
    /// What went wrong with what was asked.
    trouble: Option<&'static str>,
}

pub struct SavedFiles {
    /// The last one first.
    shown: Vec<Saved>,
    next: usize,
    is_under: bool,
    /// The pointer or the keyboard is on it, so it stays.
    is_held: bool,
    focus: FocusHandle,
    goes: Option<Task<()>>,
}

struct Shared(Entity<SavedFiles>);
impl Global for Shared {}

/// It's there now.
pub fn add(path: PathBuf, cx: &mut App) {
    SavedFiles::of(cx).update(cx, |files, cx| files.add(path, cx));
}

/// What the system would run instead of opening it: somebody runs that themselves, from its folder.
fn is_program(path: &Path) -> bool {
    const PROGRAMS: &str = "exe msi msix msp appx appxbundle bat cmd com scr pif cpl ps1 psm1 vbs vbe js jse wsf wsh hta jar lnk url \
        reg inf application appref-ms gadget sh bash zsh csh command tool run bin appimage desktop deb rpm snap flatpak \
        flatpakref app pkg mpkg dmg workflow scpt py pyw pl rb php";
    // Windows takes no notice of dots and spaces at the end.
    let name = path.file_name().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
    let end = name.trim_end_matches(['.', ' ']).rsplit_once('.').map(|(_, end)| end);
    end.is_some_and(|end| PROGRAMS.split_whitespace().any(|it| it == end))
}

fn called(path: Option<&Path>) -> SharedString {
    let name = path.and_then(Path::file_name).unwrap_or_default();
    name.to_string_lossy().into_owned().into()
}

/// What's left to do.
struct Then {
    /// In its folder.
    is_shown: bool,
    /// There's no more to do with it.
    is_over: bool,
}

const MISSING: &str = "media.save.missing";

fn open(path: &Path) -> Result<Then, &'static str> {
    if !path.exists() {
        return Err(MISSING);
    }
    let is_shown = is_program(path);
    if !is_shown {
        files::open(path).map_err(|_| "media.save.noApp")?;
    }
    Ok(Then { is_shown, is_over: true })
}

fn show(path: &Path) -> Result<Then, &'static str> {
    if path.exists() { Ok(Then { is_shown: true, is_over: false }) } else { Err(MISSING) }
}

/// To the bin, or for good where there's none. One that's gone already is what they wanted.
fn delete(path: &Path) -> Result<Then, &'static str> {
    if path.exists() && files::bin(path).is_err() {
        std::fs::remove_file(path).map_err(|_| "media.save.deleteFailed")?;
    }
    Ok(Then { is_shown: false, is_over: true })
}

impl SavedFiles {
    pub fn of(cx: &mut App) -> Entity<Self> {
        if let Some(Shared(files)) = cx.try_global() {
            return files.clone();
        }
        let files = cx.new(|cx| Self {
            shown: Vec::new(),
            next: 0,
            is_under: false,
            is_held: false,
            focus: cx.focus_handle(),
            goes: None,
        });
        cx.set_global(Shared(files.clone()));
        files
    }

    pub fn is_empty(&self) -> bool {
        self.shown.is_empty()
    }

    fn add(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let id = self.next;
        self.next += 1;
        // Saved over what was there before.
        self.shown.retain(|one| one.path != path);
        let (name, folder) = (called(Some(&path)), called(path.parent()));
        self.shown.insert(0, Saved { id, path, name, folder, trouble: None });
        self.shown.truncate(MOST);
        self.wait(cx);
        cx.notify();
    }

    /// From now on, unless it's held.
    fn wait(&mut self, cx: &mut Context<Self>) {
        self.goes = (!self.is_held).then(|| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(STAYS).await;
                let _ = this.update(cx, Self::close);
            })
        });
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.shown.clear();
        (self.is_under, self.is_held, self.goes) = (false, false, None);
        cx.notify();
    }

    fn forget(&mut self, id: usize, cx: &mut Context<Self>) {
        self.shown.retain(|one| one.id != id);
        if self.shown.is_empty() {
            self.close(cx);
        }
        cx.notify();
    }

    fn say(&mut self, id: usize, trouble: &'static str, cx: &mut Context<Self>) {
        if let Some(one) = self.shown.iter_mut().find(|one| one.id == id) {
            one.trouble = Some(trouble);
        }
        cx.notify();
    }

    /// `does` waits for the disk and the system, so it's away from the window.
    fn ask(
        &self,
        id: usize,
        does: impl FnOnce(&Path) -> Result<Then, &'static str> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(one) = self.shown.iter().find(|one| one.id == id) else { return };
        let path = one.path.clone();
        let doing = cx.background_spawn(async move {
            let done = does(&path);
            (path, done)
        });
        cx.spawn(async move |this, cx| {
            let (path, done) = doing.await;
            let _ = this.update(cx, |this, cx| match done {
                Ok(then) => {
                    if then.is_shown {
                        cx.reveal_path(&path);
                    }
                    if then.is_over {
                        this.forget(id, cx);
                    }
                }
                Err(trouble) => this.say(id, trouble, cx),
            });
        })
        .detach();
    }

    fn header(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let colours = cx.colours();
        let (front, under) = (colour(colours.fg_muted), colour(colours.fg));
        let behind = colour(colours.bg_elevated_hover);
        let check = icon(icon::CIRCLE_CHECK).size(px(14.)).text_color(colour(colours.success));
        let focus = own_focus("close-saved".into(), window, cx).tab_stop(true);
        let close = div()
            .id("close-saved")
            .named("close-saved")
            .group("close-saved")
            .role(Role::Button)
            .aria_label(cx.t("common.close"))
            .track_focus(&focus)
            .relative()
            .flex_none()
            .size(px(26.))
            .mr(px(-4.))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .hover(|it| it.bg(behind))
            .cursor_pointer()
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.close(cx)))
            .child(
                icon(icon::XMARK)
                    .size(px(13.33))
                    .text_color(front)
                    .group_hover("close-saved", |it| it.text_color(under)),
            )
            .children(ring(&focus, 13., 0., window, cx));
        let title = div().flex_1().font_weight(FontWeight::BOLD);
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(TEXT_MD))
            // As wide as every sign of today's.
            .child(div().w(px(17.5)).flex().justify_center().child(check))
            .child(title.child(text(cx.t("media.save.done"))))
            .child(close)
    }

    fn one(&self, one: &Saved, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let id = one.id;
        let colours = cx.colours();
        let sign = icon(icon::FILE).size(px(15.)).text_color(colour(colours.fg));
        let sign = div()
            .flex_none()
            .size(px(34.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.))
            .bg(colour(colours.accent_soft))
            .child(sign);
        let (says, front) = match one.trouble {
            Some(trouble) => (cx.t(trouble), colours.danger_text),
            None => (cx.t_with("media.save.savedIn", &[("folder", &one.folder)]), colours.fg_muted),
        };
        let name = div()
            .id(("saved-name", id))
            .truncate()
            .text_size(px(TEXT_MD))
            .font_weight(FontWeight::SEMIBOLD)
            .tooltip(tip(one.name.clone()))
            .child(text(one.name.clone()));
        let says = div().text_size(px(12.)).text_color(colour(front)).child(text(says));
        let words = div().flex_1().min_w_0().flex().flex_col().line_height(relative(1.3));
        let file = div().flex().items_center().gap(px(10.)).child(sign);
        let file = file.child(words.child(name).child(says));

        let plain = (colour(colours.bg_elevated_hover), colour(colours.fg));
        let opens = Look {
            is: (colour(colours.accent), colour(colours.on_accent)),
            under: (colour(colours.accent_hover), colour(colours.on_accent)),
            sign: None,
        };
        let shows = Look { is: plain, under: plain, sign: Some(icon::FOLDER_OPEN) };
        let deletes = Look {
            is: plain,
            under: (colour(colours.danger), colour(colours.on_accent)),
            sign: Some(icon::TRASH),
        };
        let actions = [
            button("open-file", id, "media.save.open", opens, window, cx)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.ask(id, open, cx))),
            button("show-in-folder", id, "media.save.showInFolder", shows, window, cx)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.ask(id, show, cx))),
            button("delete-file", id, "media.save.delete", deletes, window, cx)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.ask(id, delete, cx))),
        ];
        div()
            .mt(px(10.))
            .pt(px(10.))
            .border_t_1()
            .border_color(colour(cx.colours().border_light))
            .child(file)
            .child(div().mt(px(10.)).flex().flex_wrap().gap(px(6.)).children(actions))
    }
}

/// What's behind it and its words, as it is and under the pointer.
struct Look {
    is: (Hsla, Hsla),
    under: (Hsla, Hsla),
    sign: Option<&'static str>,
}

fn button(
    name: &'static str,
    id: usize,
    label: &'static str,
    look: Look,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let focus = own_focus((name, id).into(), window, cx).tab_stop(true);
    let (behind, front) = look.under;
    let group = SharedString::from(format!("{name} {id}"));
    let sign = look.sign.map(|path| {
        let sign = icon(path).size(px(13. * icon::wide(path))).text_color(look.is.1);
        sign.group_hover(group.clone(), |it| it.text_color(front))
    });
    div()
        .id((name, id))
        .named(name)
        .group(group.clone())
        .role(Role::Button)
        .aria_label(cx.t(label))
        .track_focus(&focus)
        .relative()
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(10.))
        .py(px(5.))
        .rounded(px(8.))
        .bg(look.is.0)
        .text_color(look.is.1)
        .hover(|it| it.bg(behind).text_color(front))
        .text_size(px(13.))
        .line_height(relative(1.5))
        .font_weight(FontWeight::SEMIBOLD)
        .whitespace_nowrap()
        .cursor_pointer()
        .children(sign)
        .child(text(cx.t(label)))
        .children(ring(&focus, 8., 0., window, cx))
}

impl Render for SavedFiles {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_held = self.is_under || self.focus.contains_focused(window, cx);
        if std::mem::replace(&mut self.is_held, is_held) != is_held {
            self.wait(cx);
        }
        let shown = std::mem::take(&mut self.shown);
        let all: Vec<_> = shown.iter().map(|one| self.one(one, window, cx)).collect();
        self.shown = shown;
        let header = self.header(window, cx);
        let colours = cx.colours();
        div()
            .id("saved")
            .named("saved")
            .role(Role::Status)
            .aria_label(cx.t("media.save.list"))
            .track_focus(&self.focus)
            // Whoever's writing goes on writing.
            .capture_any_mouse_down(|_, window, _| window.prevent_default())
            .on_hover(cx.listener(|this, is_under, _, cx| {
                this.is_under = *is_under;
                cx.notify();
            }))
            .occlude()
            .absolute()
            .top(px(ABOVE))
            .right(px(12.))
            .w(px(340.))
            .max_w(relative(0.95))
            .pt(px(10.))
            .px(px(12.))
            .pb(px(12.))
            .border_1()
            .border_color(colour(colours.border_dark))
            .rounded(px(12.))
            .bg(colour(colours.bg_elevated))
            .shadow(vec![falls(colours.shadow, 10., 30.)])
            .text_color(colour(colours.fg))
            .child(header)
            .children(all)
            .with_animation(
                "saved-comes",
                Animation::new(COMES).with_easing(ease_out),
                |it, done| it.opacity(done).top(px(ABOVE - 12. * (1. - done))),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_are_only_shown() {
        for name in ["setup.exe", "Setup.EXE", "it.tar.sh", "x.AppImage", "a.exe. ", "b.url"] {
            assert!(is_program(Path::new(name)), "{name}");
        }
        for name in ["photo.png", "exe", "notes.exe.txt", "book.epub", ""] {
            assert!(!is_program(Path::new(name)), "{name}");
        }
    }
}
