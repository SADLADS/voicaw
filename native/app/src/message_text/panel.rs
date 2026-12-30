//! What a bot sends with its text, in frames of their own (`Embed` in `MessageEmbeds.jsx`). Their words are lines of the
//! message: selected, copied and spoken with it.

use std::sync::Arc;

use gpui::{
    AnyView, App, Context, Div, Entity, FontWeight, ObjectFit, Pixels, Role, Window, div, img,
    prelude::*, px,
};
use voicaw_client::attachment::Stored;
use voicaw_client::chat::{Byline, Field, Panel, Picture as Pictured};
use voicaw_client::dates::Moment;
use voicaw_client::formatted::{Block, Link, read_on};
use voicaw_client::theme::{Colour, Colours, Theme};

use super::preview::{frame, in_one};
use super::words::{Row, Target};
use super::{Codes, Look, Made, MessageText, Path, Texts, make, margins};
use crate::look::Looks;
use crate::named::Named;
use crate::pictures::{Chosen, Picture, PictureView, Shape, Small, Source, small};
use crate::rich_text;
use crate::ui::colour;

/// How its text looks where nothing's marked.
const PLAIN: Look =
    Look { size: px(14.), line_height: px(22.4), weight: FontWeight::NORMAL, is_large: false };
/// A field's name.
const NAME: Look = Look { weight: FontWeight::BOLD, ..PLAIN };
/// Who it's from has a larger one than what's under it.
const AUTHOR_ICON: u32 = 24;
const FOOTER_ICON: u32 = 20;

pub(super) struct Shown {
    of: Panel,
    /// What its site, author and title lead to.
    links: [Option<Arc<Link>>; 3],
    description: Vec<Block>,
    /// The name and value of each, and whether others are beside it.
    fields: Vec<([Vec<Block>; 2], bool)>,
    image: Option<Entity<PictureView>>,
    thumbnail: Option<Entity<PictureView>>,
}

/// One, ready to be drawn.
pub(super) struct Ready {
    bar: Option<Colour>,
    pub parts: Vec<Part>,
    thumbnail: Option<AnyView>,
}

pub(super) enum Part {
    Words(Vec<Made>),
    /// After a small round picture: what it is, how large, and how far from them.
    Beside(Small, bool, Pixels, Pixels, Vec<Made>),
    Fields(Vec<([Vec<Made>; 2], bool)>),
    Picture(AnyView),
}

fn source(of: &Pictured) -> Source {
    let url = of.file.url.clone();
    if of.is_ours { Source::Stored(Stored::Plain(url)) } else { Source::Site(url) }
}

fn view(
    of: Option<&Pictured>,
    shape: Shape,
    before: &[Shown],
    cx: &mut Context<MessageText>,
) -> Option<Entity<PictureView>> {
    let of = of?;
    let (file, url) = (of.file.clone(), of.file.url.clone());
    let picture = Picture { source: source(of), ..Picture::of_site(file, &url) };
    let mut there = before.iter().flat_map(|one| [&one.image, &one.thumbnail]).flatten();
    let is_it = |one: &&Entity<PictureView>| one.read(cx).is_of(&picture, shape);
    let there = there.find(is_it).cloned();
    Some(there.unwrap_or_else(|| {
        let view = cx.new(|cx| PictureView::new(picture, shape, cx));
        cx.subscribe(&view, |this, view, chosen: &Chosen, cx| {
            this.press(Target::of(chosen, &view, cx), false, cx);
        })
        .detach();
        view
    }))
}

impl Shown {
    /// `before`: those that were there, whose pictures stay. `spoilers`: how many the message has before it.
    pub fn new(
        of: &Panel,
        before: &[Self],
        spoilers: &mut u16,
        cx: &mut Context<MessageText>,
    ) -> Self {
        let link = |of: &Option<Byline>| {
            let address = of.as_ref()?.link.clone()?;
            Some(Arc::new(Link { address, title: None }))
        };
        let description = of.description.as_deref().unwrap_or_default();
        let description = read_on(description, spoilers);
        let mut field = |Field { name, value, is_inline }: &Field| {
            ([name, value].map(|text| read_on(text, spoilers)), *is_inline)
        };
        Self {
            links: [&of.site, &of.author, &of.title].map(link),
            description,
            fields: of.fields.iter().map(&mut field).collect(),
            image: view(of.image.as_ref(), Shape::Wide, before, cx),
            thumbnail: view(of.thumbnail.as_ref(), Shape::Small, before, cx),
            of: of.clone(),
        }
    }

    /// Its texts, in the order that they're drawn in.
    pub fn texts(&self) -> impl Iterator<Item = (&[Block], Pixels)> {
        let fields = self.fields.iter().flat_map(|(both, _)| both);
        [&self.description].into_iter().chain(fields).map(|blocks| (&**blocks, PLAIN.size))
    }

    pub fn ready(&self, texts: &Texts, codes: &mut Codes<'_>, theme: Theme, cx: &App) -> Ready {
        let colours = theme.colours();
        let [site_link, author_link, title_link] = &self.links;
        let line = |words: &str, link: &Option<Arc<Link>>, is_small, weight| {
            line(words, link.as_ref(), is_small, weight, texts, colours)
        };
        let beside =
            |of: Option<&Byline>, side: u32, gap, words| match of.and_then(|of| of.icon.as_ref()) {
                Some((icon, size)) => {
                    let url = icon.file.url.clone();
                    let small = if icon.is_ours { Small::Stored(url) } else { Small::Site(url) };
                    let side = px(size.unwrap_or(side) as f32);
                    Part::Beside(small, icon.is_ours, side, px(gap), words)
                }
                None => Part::Words(words),
            };
        let Panel { site, author, title, footer, at, .. } = &self.of;
        let mut parts = Vec::new();
        if let Some(site) = site {
            parts.push(Part::Words(line(&site.words, site_link, true, FontWeight::NORMAL)));
        }
        if let Some(author) = author {
            let words = line(&author.words, author_link, false, FontWeight::SEMIBOLD);
            parts.push(beside(Some(author), AUTHOR_ICON, 8., words));
        }
        if let Some(title) = title {
            parts.push(Part::Words(line(&title.words, title_link, false, FontWeight::BOLD)));
        }
        if !self.description.is_empty() {
            parts.push(Part::Words(make(&self.description, PLAIN, texts, codes, theme)));
        }
        if !self.fields.is_empty() {
            let field = |([name, value], is_inline): &([Vec<Block>; 2], bool)| {
                let name = make(name, NAME, texts, codes, theme);
                ([name, make(value, PLAIN, texts, codes, theme)], *is_inline)
            };
            parts.push(Part::Fields(self.fields.iter().map(field).collect()));
        }
        parts.extend(self.image.clone().map(|it| Part::Picture(it.into())));
        let time = at.map(|at| texts.dates.date_and_time(Moment::here(at)));
        let said = match (footer.as_ref().map(|it| &it.words), time) {
            (Some(text), Some(time)) => {
                let values: [(&str, &dyn std::fmt::Display); 2] = [("text", text), ("time", &time)];
                Some(cx.t_with("media.embeds.footerWithTime", &values).to_string())
            }
            (text, time) => text.cloned().or(time),
        };
        if let Some(said) = said {
            let words = line(&said, &None, true, FontWeight::NORMAL);
            parts.push(beside(footer.as_ref(), FOOTER_ICON, 8., words));
        }
        Ready {
            bar: self.of.colour.map(Colour::solid),
            parts,
            thumbnail: self.thumbnail.clone().map(Into::into),
        }
    }
}

/// Text that's no markdown.
fn line(
    words: &str,
    link: Option<&Arc<Link>>,
    is_small: bool,
    weight: FontWeight,
    texts: &Texts,
    colours: &Colours,
) -> Vec<Made> {
    let (size, line_height) = if is_small { (12., 19.2) } else { (14., 22.4) };
    let shade = match link {
        Some(_) => colours.link,
        None if is_small => colours.fg_muted,
        None => colours.fg,
    };
    let is_over = |link: &Arc<Link>| matches!(&texts.over, Some(Target::Link(over)) if Arc::ptr_eq(over, link));
    let underline = link.is_some_and(is_over);
    let look =
        rich_text::Look { weight, underline, ..rich_text::Look::plain(px(size), colour(shade)) };
    let mut row = Row::default();
    let range = row.add(&in_one(words), look);
    row.targets.extend(link.map(|link| (range, Target::Link(link.clone()))));
    let rows = vec![row.done(look, px(line_height))];
    vec![Made::Lines { rows, margins: (0., 0.), heading: None, is_joined: true }]
}

impl Part {
    /// Its lines from top to bottom.
    pub fn blocks(&self) -> Vec<&[Made]> {
        match self {
            Self::Words(blocks) | Self::Beside(.., blocks) => vec![blocks],
            Self::Fields(fields) => {
                fields.iter().flat_map(|(both, _)| both).map(|it| &**it).collect()
            }
            Self::Picture(_) => Vec::new(),
        }
    }
}

impl MessageText {
    pub(super) fn panel(
        &self,
        ready: &Ready,
        path: &mut Path<'_>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let id = ("panel", path.line);
        let first = path.lines_of.get(path.line);
        let around = std::mem::replace(&mut path.look, PLAIN);
        let mut body = div().flex_1().min_w_0().flex().flex_col().gap(px(6.));
        for part in &ready.parts {
            body = body.child(match part {
                Part::Words(blocks) => self.inside(blocks, path, window, cx),
                Part::Beside(icon, is_ours, side, gap, blocks) => {
                    let words = self.inside(blocks, path, window, cx).min_w_0();
                    // Another site would learn who looks at it.
                    let is_shown = *is_ours || cx.settings().privacy.link_pictures;
                    let icon = is_shown.then(|| {
                        let icon = img(small(icon.clone(), *side)).object_fit(ObjectFit::Cover);
                        icon.flex_none().size(*side).mr(*gap).rounded_full()
                    });
                    div().flex().items_center().children(icon).child(words)
                }
                Part::Fields(fields) => self.fields(fields, path, window, cx),
                Part::Picture(view) => div().child(view.clone()),
            });
        }
        path.look = around;
        frame(ready.bar, body, ready.thumbnail.clone(), cx.colours())
            .named_as(|| {
                let words = first.map(|line| line.spoken(0..line.length(), ""));
                format!("panel {}", words.unwrap_or_default())
            })
            .id(id)
            .role(Role::Article)
    }

    /// Three beside each other, or one that wants the whole row.
    fn fields(
        &self,
        fields: &[([Vec<Made>; 2], bool)],
        path: &mut Path<'_>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        const BESIDE: usize = 3;
        let mut rows: Vec<(Vec<Div>, bool)> = Vec::new();
        for (both, is_inline) in fields {
            let field = both.iter().map(|blocks| self.inside(blocks, path, window, cx));
            let field = div().flex_1().min_w_0().children(field.collect::<Vec<_>>());
            match rows.last_mut() {
                Some((row, true)) if *is_inline && row.len() < BESIDE => row.push(field),
                _ => rows.push((vec![field], *is_inline)),
            }
        }
        let rows = rows.into_iter().map(|(row, is_inline)| {
            let missing = if is_inline { BESIDE - row.len() } else { 0 };
            let nothing = (0..missing).map(|_| div().flex_1());
            div().flex().gap(px(8.)).children(row).children(nothing)
        });
        div().flex().flex_col().gap(px(8.)).children(rows)
    }

    /// With the room above its first block and below its last.
    fn inside(
        &self,
        blocks: &[Made],
        path: &mut Path<'_>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let above = blocks.first().map_or(0., |block| margins(block).0);
        let below = blocks.last().map_or(0., |block| margins(block).1);
        self.column(blocks, path, window, cx).pt(px(above)).pb(px(below))
    }
}
