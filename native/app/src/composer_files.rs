//! The files of a message that's being written (`hooks/useAttachmentDrafts.js`, `useFileDrop.js`): picked, pasted or dropped, and
//! how far they are once it's sent.

use std::fmt::Display;
use std::path::PathBuf;

use gpui::{
    Animation, AnimationExt, App, ClipboardEntry, ClipboardItem, Context, FontWeight, Image,
    ImageFormat, PathPromptOptions, Role, SharedString, Window, anchored, deferred, div, point,
    prelude::*, px, relative,
};
use voicaw_client::attachment::{Source, kind_of, largest_file};
use voicaw_client::chat::Attached;
use voicaw_client::theme::{Colour, Colours};

use crate::assets::icon;
use crate::attaching;
use crate::composer::Composer;
use crate::downloads::in_words;
use crate::look::Looks;
use crate::named::Named;
use crate::title_bar;
use crate::ui::{colour, ease_out, falls, icon, text};

/// One that may be attached.
struct Given {
    name: String,
    kind: String,
    source: Source,
}

impl Given {
    fn of(path: PathBuf) -> Option<Self> {
        let name = path.file_name()?.to_string_lossy().into_owned();
        Some(Self { kind: kind_of(&name).to_owned(), name, source: Source::file(path).ok()? })
    }

    /// As browsers call one that's pasted.
    fn picture(image: &Image) -> Self {
        let end = match image.format() {
            ImageFormat::Jpeg => "jpg",
            ImageFormat::Webp => "webp",
            ImageFormat::Gif => "gif",
            ImageFormat::Bmp => "bmp",
            ImageFormat::Tiff => "tiff",
            ImageFormat::Svg => "svg",
            _ => "png",
        };
        let name = format!("image.{end}");
        let source = Source::memory(image.bytes());
        Self { kind: image.format().mime_type().to_owned(), name, source }
    }
}

impl Composer {
    pub(crate) fn pick_files(&self, cx: &mut Context<Self>) {
        let wanted =
            PathPromptOptions { files: true, directories: false, multiple: true, prompt: None };
        let picked = cx.prompt_for_paths(wanted);
        cx.spawn(async move |this, cx| {
            let picked = picked.await;
            // Fails when the chat's been left.
            let _ = this.update(cx, |this, cx| match picked {
                Ok(Ok(Some(paths))) => this.attach_files(paths, cx),
                Ok(Ok(None)) | Err(_) => {}
                // There's nothing that asks.
                Ok(Err(_)) => this.say(Some(cx.t("media.upload.failed")), cx),
            });
        })
        .detach();
    }

    pub(crate) fn paste_files(&mut self, item: &ClipboardItem, cx: &mut Context<Self>) {
        if self.around().is_text_only() {
            return;
        }
        let entries = item.entries().iter();
        let paths = entries.clone().filter_map(|entry| match entry {
            ClipboardEntry::ExternalPaths(paths) => Some(paths.paths().to_vec()),
            _ => None,
        });
        let paths: Vec<_> = paths.flatten().collect();
        // Where files are copied, a picture beside them is only of what they look like there.
        if !paths.is_empty() {
            return self.attach_files(paths, cx);
        }
        let pictures = entries.filter_map(|entry| match entry {
            ClipboardEntry::Image(image) => Some(Given::picture(image)),
            _ => None,
        });
        self.attach(pictures.collect(), cx);
    }

    /// In the order they were given in.
    pub fn attach_files(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        // The disk may be slow, or far away.
        let look = cx.background_executor().spawn(async move {
            let all = paths.len();
            let given: Vec<_> = paths.into_iter().filter_map(Given::of).collect();
            (given.len() == all, given)
        });
        cx.spawn(async move |this, cx| {
            let (is_all, given) = look.await;
            // Fails when the chat's been left.
            let _ = this.update(cx, |this, cx| {
                this.attach(given, cx);
                // Folders, and what can't be read.
                if !is_all && this.trouble_said().is_none() {
                    this.say(Some(cx.t("media.upload.failed")), cx);
                }
            });
        })
        .detach();
    }

    fn attach(&mut self, given: Vec<Given>, cx: &mut Context<Self>) {
        if given.is_empty() {
            return;
        }
        let limit = self.around().largest_upload();
        let (given, large): (Vec<_>, Vec<_>) =
            given.into_iter().partition(|one| one.source.size() <= largest_file(limit));
        let trouble = (!large.is_empty()).then(|| {
            let names: Vec<_> = large.iter().map(|one| one.name.as_str()).collect();
            let (names, limit) = (names.join(", "), in_words(limit, cx));
            let values: [(&str, &dyn Display); 2] = [("names", &names), ("limit", &limit)];
            cx.t_count("media.drafts.tooBig", large.len() as u64, &values)
        });
        self.say(trouble, cx);
        let made: Vec<_> = given
            .iter()
            .map(|one| Attached::new(&one.name, &one.kind, one.source.clone()))
            .collect();
        let (files, looking): (Vec<_>, Vec<_>) = made.into_iter().unzip();
        let to_look: Vec<_> = given.into_iter().zip(looking).collect();
        cx.background_executor()
            .spawn(async move {
                // One after the other: a large picture takes a lot of memory.
                for (one, looking) in to_look {
                    looking.found(attaching::look(&one.source, &one.kind, &one.name));
                }
            })
            .detach();
        self.add_files(files, cx);
    }

    /// Under the box, for as long as something's uploaded for this chat: as Chrome draws a `<progress>`.
    pub(crate) fn how_far(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let percent = self.uploaded()?;
        let shades = if cx.theme().is_light() {
            [Colour(0x0075_ffff), Colour(0xefef_efff), Colour(0xb2b2_b2ff)]
        } else {
            [Colour(0x99c8_ffff), Colour(0x3b3b_3bff), Colour(0x8585_85ff)]
        };
        let [done, behind, edge] = shades.map(colour);
        let part = relative(f32::from(percent) / 100.);
        let bar = div()
            .id("uploaded")
            .role(Role::ProgressIndicator)
            .aria_label(cx.t_with("chat.share.uploading", &[("percent", &percent.to_string())]))
            .h(px(8.))
            .mt(px(6.))
            .mb(px(10.))
            .border_1()
            .border_color(edge)
            .rounded(px(4.))
            .bg(behind)
            .overflow_hidden()
            .child(div().h_full().w(part).rounded_l(px(3.)).bg(done));
        Some(div().flex_none().child(bar).named("uploaded"))
    }
}

/// Over the whole window while files are dragged over it (`FileDropOverlay.jsx`). `name`: of the chat they'd go to.
pub(crate) fn drop_here(
    name: &str,
    colours: &Colours,
    window: &Window,
    cx: &App,
) -> impl IntoElement + use<> {
    let front = colour(colours.on_accent);
    let size = window.viewport_size();
    let under_bar = px(title_bar::HEIGHT);
    let inside = div()
        .border_2()
        .border_dashed()
        .border_color(front)
        .rounded(px(8.))
        .flex()
        .flex_col()
        .items_center()
        .child(icon(icon::UPLOAD).size(px(32.)).mt(px(28.)).mb(px(14.)).text_color(front))
        .child(
            div()
                .max_w_full()
                .px(px(16.))
                .text_size(px(20.))
                .line_height(px(30.))
                .font_weight(FontWeight::BOLD)
                .text_center()
                .child(text(cx.t_with("media.fileDrop.title", &[("name", &name)]))),
        )
        .child(
            div()
                .px(px(16.))
                .pt(px(4.))
                .pb(px(28.))
                .text_size(px(14.))
                .line_height(px(21.))
                .opacity(0.85)
                .text_center()
                .child(text(cx.t("media.fileDrop.hint"))),
        );
    let card = div()
        .w(px(320.).min(size.width - px(32.)))
        .p(px(8.))
        .rounded(px(12.))
        .bg(colour(colours.accent))
        .text_color(front)
        .shadow(vec![falls(colours.popup_shadow, 8., 24.)])
        .child(inside);
    let comes = Animation::new(std::time::Duration::from_millis(120)).with_easing(ease_out);
    let over = div()
        .id(SharedString::new_static("drop-here"))
        .role(Role::Status)
        .w(size.width)
        .h(size.height - under_bar)
        .flex()
        .items_center()
        .justify_center()
        .bg(gpui::black().opacity(0.6))
        .child(card)
        .with_animation("drop-comes", comes, |it, at| it.opacity(at));
    let placed =
        anchored().position(point(px(0.), under_bar)).child(div().child(over).named("drop-here"));
    deferred(placed).with_priority(2)
}
