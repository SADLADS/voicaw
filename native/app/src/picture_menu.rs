//! What can be done with a picture (`ImageMenu.jsx`, `imageActions.js`): with a right click on it in a message, and in the
//! viewer. Another site's has a link. One of an encrypted chat has none to share, so the web app opens where it is:
//! which chat, message and file, but not its key.

use std::io::Cursor;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{App, ClipboardItem, Image, ImageFormat, Pixels, Point, SharedString, Task, Window};
use voicaw_client::attachment::{mark, safe_name};
use voicaw_client::problem::Problem;

use crate::assets::icon;
use crate::form::open_link;
use crate::look::Looks;
use crate::menu::{self, Entry, Item, Picked};
use crate::pictures::{Shot, decode::still, file};
use crate::{file_dialog, saved, toast};

/// Where it's opened in the browser, if it can be. `place`: a link to its message in the web app, with a query.
pub fn opens(shot: &Shot, place: Option<&str>) -> Option<String> {
    if let Some(link) = shot.link() {
        return Some(link.to_owned());
    }
    let (place, stored) = (place?, shot.stored_as()?);
    Some(format!("{place}&image={stored}"))
}

pub fn show(
    shot: &Arc<Shot>,
    place: Option<Rc<str>>,
    at: Point<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let (copied, saved) = (shot.clone(), shot.clone());
    let copies = Item::new(cx.t("media.image.copyImage")).icon(icon::COPY);
    let saves = Item::new(cx.t("media.image.saveImage")).icon(icon::DOWNLOAD);
    let mut all: Vec<Entry> = vec![
        copies.on_pick_waiting(move |_, _, cx| copy(&copied, cx)).into(),
        saves.on_pick_waiting(move |_, _, cx| save(&saved, cx)).into(),
    ];
    let opened = opens(shot, place.as_deref());
    if opened.is_some() {
        all.push(Entry::Line);
    }
    if let Some(link) = shot.link().map(str::to_owned) {
        let copies = Item::new(cx.t("media.image.copyLink")).icon(icon::LINK);
        let copies = copies.on_pick(move |_, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(link.clone()));
        });
        all.push(copies.into());
    }
    all.extend(opened.map(|link| {
        let has_link = shot.link().is_some();
        let label = if has_link { "media.image.openLink" } else { "media.image.openImage" };
        let opens = Item::new(cx.t(label)).icon(icon::ARROW_UP_RIGHT_FROM_SQUARE);
        opens.on_pick(move |_, cx| open_link(&link, cx)).into()
    }));
    let label = match shot.name.is_empty() {
        true => cx.t("media.image.menuTitle"),
        false => shot.name.clone(),
    };
    menu::open(label, menu::at(at), all, window, cx);
}

/// As what every program takes. The first of those that move.
fn as_png(file: &[u8]) -> Option<Vec<u8>> {
    if image::guess_format(file).ok() == Some(image::ImageFormat::Png) {
        return Some(file.to_vec());
    }
    let mut png = Cursor::new(Vec::new());
    still(file)?.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(png.into_inner())
}

fn copy(shot: &Shot, cx: &mut App) -> Picked {
    let coming = file(&shot.source, cx);
    let why = match shot.source.is_outside() {
        true => cx.t("media.image.cantBeCopied"),
        false => cx.t("media.image.copyFailed"),
    };
    cx.spawn(async move |cx| {
        let file = coming.await.ok_or(why.clone())?;
        let png = cx.background_executor().spawn(async move { as_png(&file) }).await.ok_or(why)?;
        let picture = Image::from_bytes(ImageFormat::Png, png);
        cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_image(&picture)));
        Ok(())
    })
}

/// Done once somebody's asked where to: it goes on after that.
pub fn save(shot: &Shot, cx: &mut App) -> Picked {
    let coming = file(&shot.source, cx);
    let (failed, link) = (cx.t("media.save.failed"), shot.link().map(str::to_owned));
    let name = match shot.name.is_empty() {
        true => cx.t("media.image.defaultFileName"),
        false => shot.name.clone(),
    };
    cx.spawn(async move |cx| {
        let Some(file) = coming.await else {
            // It may be had from its site.
            let Some(link) = link else { return Err(failed) };
            cx.update(|cx| open_link(&link, cx));
            return Ok(());
        };
        cx.update(|cx| write(file, &name, failed, cx).detach());
        Ok(())
    })
}

/// Asks where to. `failed`: what's said if it can't be.
pub fn write(file: Arc<Vec<u8>>, name: &str, failed: SharedString, cx: &mut App) -> Task<()> {
    let name = safe_name(name);
    let asked = file_dialog::where_to(&file_dialog::downloads(), &name, cx);
    cx.spawn(async move |cx| {
        let is_saved = match asked.await {
            Ok(Ok(Some(to))) => {
                let path = to.clone();
                let write = async move { std::fs::write(&to, &*file).map(|()| mark(&to)).is_ok() };
                let is_saved = cx.background_executor().spawn(write).await;
                if is_saved {
                    cx.update(|cx| saved::add(path, cx));
                }
                is_saved
            }
            Ok(Ok(None)) | Err(_) => true,
            Ok(Err(_)) => false,
        };
        if !is_saved {
            cx.update(|cx| toast::error(failed, Problem::new(name), cx));
        }
    })
}
