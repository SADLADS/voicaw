//! Small pictures that are drawn in many places at once: people's and groups' own, and the emoji that somebody added.
//! Each is read once for the size it has, and kept until whoever's logged in leaves.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    App, AsyncApp, EntityId, Global, ImageCacheError, ImageSource, ObjectFit, Pixels, RenderImage,
    Task, Window, div, img, prelude::*, px,
};
use voicaw_client::attachment::Stored;
use voicaw_client::chat::Chats;
use voicaw_client::encryption::Picture;

use super::decode;
use super::files::{Source, file};
use crate::look::Looks;
use crate::ui::{colour, text};

/// Between tries of one that couldn't be had, while it's looked at.
const AGAIN: Duration = Duration::from_secs(60);

/// What today's app has for somebody whose account is gone.
const NOBODY: &[u8] = include_bytes!("../../../../client/src/assets/images/default.png");

/// Where one comes from.
#[derive(Clone)]
pub enum Small {
    /// Among the server's files, by its address.
    Stored(String),
    /// Another site's, which learns who looks: only if that's what somebody wants.
    Site(String),
    /// By the group's id: only its members can read it.
    Group(Chats, String, Picture),
    Nobody,
}

impl Small {
    /// Another picture has another.
    fn name(&self) -> String {
        match self {
            Self::Stored(address) => address.clone(),
            Self::Site(address) => format!("site {address}"),
            Self::Group(_, group, picture) => format!("group {group} {}", picture.id()),
            Self::Nobody => String::new(),
        }
    }

    async fn fetch(&self, cx: &mut AsyncApp) -> Option<Arc<Vec<u8>>> {
        match self {
            Self::Stored(address) => {
                let source = Source::Stored(Stored::Plain(address.clone()));
                cx.update(|cx| file(&source, cx)).await
            }
            Self::Site(address) => {
                let source = Source::Site(address.clone());
                cx.update(|cx| file(&source, cx)).await
            }
            Self::Group(chats, group, picture) => {
                chats.group_picture(group, picture.clone()).await.ok().map(Arc::new)
            }
            Self::Nobody => Some(Arc::new(NOBODY.to_vec())),
        }
    }
}

type Seen = Option<Arc<RenderImage>>;

#[derive(Default)]
struct Kept {
    /// None until it's been tried.
    seen: Option<Seen>,
    tried: Option<Instant>,
    coming: Option<Task<()>>,
    /// Who's to be drawn again once it's there.
    views: HashSet<EntityId>,
}

/// By their names, and how many of the screen's pixels they have.
#[derive(Default)]
struct Smalls(HashMap<(String, u32), Kept>);

impl Global for Smalls {}

/// One to be drawn `side` across. Nothing's there while it's fetched, and its element's fallback if it can't be.
pub fn small(of: Small, side: Pixels) -> ImageSource {
    let (name, of) = (of.name(), Rc::new(of));
    ImageSource::from(move |window: &mut Window, cx: &mut App| {
        let across = (f32::from(side) * window.scale_factor()).ceil() as u32;
        let seen = look((name.clone(), across), &of, window.current_view(), cx)?;
        Some(seen.ok_or_else(|| ImageCacheError::Asset("it can't be had".into())))
    })
}

/// An emoji somebody added, or its name if it's been deleted.
#[derive(IntoElement)]
pub struct Emoji {
    pub picture: ImageSource,
    pub name: String,
    /// How large it is, and what's left at its sides.
    pub side: Pixels,
    pub beside: Pixels,
}

impl RenderOnce for Emoji {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let is_gone = matches!(&self.picture, ImageSource::Custom(look) if matches!(look(window, cx), Some(Err(_))));
        if is_gone {
            let shade = colour(cx.colours().fg_muted);
            // As low as the words around it.
            return div()
                .relative()
                .top(px(1.))
                .text_color(shade)
                .child(text(format!(":{}:", self.name)));
        }
        // It has an id to move by.
        let picture = img(self.picture).id("emoji").size(self.side);
        div().child(picture.mx(self.beside).object_fit(ObjectFit::Contain))
    }
}

fn look(key: (String, u32), of: &Rc<Small>, view: EntityId, cx: &mut App) -> Option<Seen> {
    let kept = cx.default_global::<Smalls>().0.entry(key.clone()).or_default();
    let is_old = kept.tried.is_none_or(|tried| tried.elapsed() > AGAIN);
    let is_wanted = !matches!(kept.seen, Some(Some(_))) && is_old && kept.coming.is_none();
    if kept.coming.is_some() || is_wanted {
        kept.views.insert(view);
    }
    let seen = kept.seen.clone();
    if is_wanted {
        let (of, across, own) = (of.clone(), key.1, key.clone());
        let coming = cx.spawn(async move |cx| {
            let file = of.fetch(cx).await;
            let read = async move { decode::small(&file?, (across, across)) };
            let seen = cx.background_executor().spawn(read).await;
            cx.update(|cx| {
                let Some(kept) = cx.default_global::<Smalls>().0.get_mut(&key) else { return };
                (kept.seen, kept.tried, kept.coming) = (Some(seen), Some(Instant::now()), None);
                for view in std::mem::take(&mut kept.views) {
                    cx.notify(view);
                }
            });
        });
        if let Some(kept) = cx.default_global::<Smalls>().0.get_mut(&own) {
            kept.coming = Some(coming);
        }
    }
    seen
}

/// Nobody's to see them after somebody's logged out.
pub fn forget_small(cx: &mut App) {
    for kept in std::mem::take(&mut cx.default_global::<Smalls>().0).into_values() {
        if let Some(Some(image)) = kept.seen {
            cx.drop_image(image, None);
        }
    }
}
