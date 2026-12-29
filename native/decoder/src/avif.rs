//! AVIF pictures taken apart (ISO/IEC 23008-12 and the AV1 Image File Format): where in the file the colours and what's
//! see-through are, and what's to be done with them. FFmpeg's own way leaves out half of it.

use std::borrow::Cow;
use std::ops::Range;
use std::time::Duration;

use rsmpeg::ffi;

/// How a picture is to be turned: `swap` puts what goes across down first, then it's mirrored.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Turn {
    pub swap: bool,
    pub flip_x: bool,
    pub flip_y: bool,
}

/// What the numbers mean, if the file says other than its pictures do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colours {
    pub primaries: ffi::AVColorPrimaries,
    pub transfer: ffi::AVColorTransferCharacteristic,
    pub matrix: ffi::AVColorSpace,
    pub range: ffi::AVColorRange,
}

/// Tiles from the left and the top, all of one size. What's past the edge isn't shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub columns: usize,
    pub width: u32,
    pub height: u32,
}

/// The colours, or what's seen of them.
pub struct Layer<'a> {
    /// AV1, each a whole picture.
    pub tiles: Vec<Cow<'a, [u8]>>,
    /// If it's more than one.
    pub grid: Option<Grid>,
}

pub struct Frame<'a> {
    pub colour: Layer<'a>,
    /// Bright where it's seen.
    pub seen: Option<Layer<'a>>,
    pub lasts: Duration,
}

/// What's the same for all of its frames.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    pub colours: Option<Colours>,
    /// The colours are already as dark as they're see-through.
    pub is_multiplied: bool,
    /// Only this part is shown: width and height, then how far its middle is from the picture's, as fractions.
    pub cut: Option<[(i32, i32); 4]>,
    pub turn: Turn,
}

pub struct Avif<'a> {
    pub frames: Vec<Frame<'a>>,
    pub look: Look,
    /// How often they're shown. None: for ever.
    pub times: Option<u32>,
}

type Kind = [u8; 4];

/// More than anybody sends, and little enough to count.
const MOST_FRAMES: u32 = 100_000;
const MOST_TILES: usize = 1024;

impl<'a> Avif<'a> {
    /// None if it isn't one, or it's damaged.
    pub fn new(file: &'a [u8]) -> Option<Self> {
        let moves = boxed(file, b"ftyp")?.starts_with(b"avis");
        let moving = || moving(file, boxed(file, b"moov")?);
        moves.then(moving).flatten().or_else(|| still(file, boxed(file, b"meta")?))
    }
}

/// Numbers one after another.
struct Numbers<'a>(&'a [u8]);

impl<'a> Numbers<'a> {
    fn bytes(&mut self, count: usize) -> Option<&'a [u8]> {
        let (these, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(these)
    }

    /// Of so many bytes, up to 8.
    fn of(&mut self, bytes: usize) -> Option<u64> {
        Some(self.bytes(bytes)?.iter().fold(0, |number, byte| number << 8 | u64::from(*byte)))
    }

    fn small(&mut self) -> Option<usize> {
        Some(self.of(1)? as usize)
    }

    fn u16(&mut self) -> Option<u32> {
        Some(self.of(2)? as u32)
    }

    fn u32(&mut self) -> Option<u32> {
        Some(self.of(4)? as u32)
    }

    fn kind(&mut self) -> Option<Kind> {
        self.bytes(4)?.try_into().ok()
    }

    /// The version and flags that many boxes begin with.
    fn version(&mut self) -> Option<(usize, u32)> {
        Some((self.small()?, self.of(3)? as u32))
    }
}

/// The boxes in one, with what's in each.
fn boxes(of: &[u8]) -> impl Iterator<Item = (Kind, &[u8])> {
    let mut rest = Numbers(of);
    std::iter::from_fn(move || {
        let whole = rest.0.len() as u64;
        let (size, kind) = (rest.u32()?, rest.kind()?);
        let (size, head) = match size {
            0 => (whole, 8),
            1 => (rest.of(8)?, 16),
            size => (size.into(), 8),
        };
        Some((kind, rest.bytes(size.checked_sub(head)?.try_into().ok()?)?))
    })
}

fn boxed<'a>(of: &'a [u8], kind: &Kind) -> Option<&'a [u8]> {
    boxes(of).find(|it| it.0 == *kind).map(|it| it.1)
}

/// One inside another inside another.
fn within<'a>(of: &'a [u8], path: &[&Kind]) -> Option<&'a [u8]> {
    path.iter().try_fold(of, |of, kind| boxed(of, kind))
}

fn part(file: &[u8], from: u64, length: u64) -> Option<Range<usize>> {
    let range = usize::try_from(from).ok()?..from.checked_add(length)?.try_into().ok()?;
    (!range.is_empty() && range.end <= file.len()).then_some(range)
}

/// How it's shown, by what's said about it, in that order.
fn look<'a>(said: impl Iterator<Item = (Kind, &'a [u8])>) -> Option<Look> {
    let mut look = Look::default();
    for (kind, said) in said {
        let mut said = Numbers(said);
        match &kind {
            b"colr" if said.kind()? == *b"nclx" => {
                let (primaries, transfer, matrix) = (said.u16()?, said.u16()?, said.u16()?);
                let is_full = said.small()? & 0x80 != 0;
                look.colours = Some(Colours {
                    primaries: primaries as _,
                    transfer: transfer as _,
                    matrix: matrix as _,
                    range: if is_full { ffi::AVCOL_RANGE_JPEG } else { ffi::AVCOL_RANGE_MPEG },
                });
            }
            b"clap" => {
                let mut cut = [(0, 0); 4];
                for (above, below) in &mut cut {
                    (*above, *below) = (said.u32()? as i32, said.u32()? as i32);
                }
                look.cut = Some(cut);
            }
            // To the left, before it's mirrored.
            b"irot" => {
                look.turn = match said.small()? & 3 {
                    0 => Turn::default(),
                    1 => Turn { swap: true, flip_x: false, flip_y: true },
                    2 => Turn { swap: false, flip_x: true, flip_y: true },
                    _ => Turn { swap: true, flip_x: true, flip_y: false },
                }
            }
            b"imir" if said.small()? & 1 == 0 => look.turn.flip_y ^= true,
            b"imir" => look.turn.flip_x ^= true,
            _ => {}
        }
    }
    Some(look)
}

struct Place {
    of: u32,
    /// Among what's said about the pictures.
    is_near: bool,
    /// From where, and how much. 0: the rest.
    parts: Vec<(u64, u64)>,
}

/// The things in a file, and what's said about them.
struct Items<'a> {
    file: &'a [u8],
    /// Where some of them are.
    near: &'a [u8],
    kinds: Vec<(u32, Kind)>,
    places: Vec<Place>,
    properties: Vec<(Kind, &'a [u8])>,
    /// Which of those are whose.
    whose: Vec<(u32, Vec<usize>)>,
    /// From one to others, and what they are to it.
    links: Vec<(Kind, u32, Vec<u32>)>,
}

impl<'a> Items<'a> {
    fn new(file: &'a [u8], meta: &'a [u8]) -> Option<Self> {
        let about = boxed(meta, b"iprp")?;
        Some(Self {
            file,
            near: boxed(meta, b"idat").unwrap_or_default(),
            kinds: kinds(boxed(meta, b"iinf")?)?,
            places: places(boxed(meta, b"iloc")?)?,
            properties: boxes(boxed(about, b"ipco")?).collect(),
            whose: whose(boxed(about, b"ipma")?)?,
            links: boxed(meta, b"iref").map_or(Some(Vec::new()), links)?,
        })
    }

    fn data(&self, id: u32) -> Option<Cow<'a, [u8]>> {
        let Place { is_near, parts, .. } = self.places.iter().find(|it| it.of == id)?;
        let from = if *is_near { self.near } else { self.file };
        let whole = |from_there: u64, length: u64| match length {
            0 => (from.len() as u64).checked_sub(from_there),
            length => Some(length),
        };
        let part = |(at, length): &(u64, u64)| part(from, *at, whole(*at, *length)?);
        if let [one] = parts.as_slice() {
            return Some(Cow::Borrowed(&from[part(one)?]));
        }
        let mut all = Vec::new();
        for one in parts {
            let one = &from[part(one)?];
            // The same part may be named again and again.
            if all.len() + one.len() > self.file.len() {
                return None;
            }
            all.extend_from_slice(one);
        }
        Some(Cow::Owned(all))
    }

    fn about(&self, id: u32) -> impl Iterator<Item = (Kind, &'a [u8])> {
        let of = self.whose.iter().filter(move |it| it.0 == id).flat_map(|it| &it.1);
        // They're counted from 1.
        of.filter_map(|at| self.properties.get(at.checked_sub(1)?).copied())
    }

    fn links(&self, kind: Kind, from: u32) -> impl Iterator<Item = u32> {
        let these = self.links.iter().filter(move |it| it.0 == kind && it.1 == from);
        these.flat_map(|it| &it.2).copied()
    }

    fn layer(&self, id: u32) -> Option<Layer<'a>> {
        let kind = self.kinds.iter().find(|it| it.0 == id)?.1;
        if kind == *b"av01" {
            return Some(Layer { tiles: vec![self.data(id)?], grid: None });
        }
        if kind != *b"grid" {
            return None;
        }
        let data = self.data(id)?;
        let mut data = Numbers(&data);
        let (_, is_large) = (data.small()?, data.small()? & 1 != 0);
        let (rows, columns) = (data.small()? + 1, data.small()? + 1);
        let mut size = || if is_large { data.u32() } else { data.u16() };
        let grid = Grid { columns, width: size()?, height: size()? };
        let tiles: Vec<u32> = self.links(*b"dimg", id).take(MOST_TILES + 1).collect();
        if tiles.len() != rows * columns || tiles.len() > MOST_TILES {
            return None;
        }
        Some(Layer {
            tiles: tiles.into_iter().map(|id| self.data(id)).collect::<Option<_>>()?,
            grid: Some(grid),
        })
    }

    /// Whether it's what's seen of another.
    fn is_seen(&self, id: u32) -> bool {
        let is = |(kind, said): (Kind, &[u8])| kind == *b"auxC" && says_seen(said);
        self.about(id).any(is)
    }
}

fn says_seen(said: &[u8]) -> bool {
    const NAMES: [&[u8]; 2] =
        [b"urn:mpeg:mpegB:cicp:systems:auxiliary:alpha\0", b"urn:mpeg:hevc:2015:auxid:1\0"];
    said.get(4..).is_some_and(|said| NAMES.iter().any(|name| said.starts_with(name)))
}

fn kinds(said: &[u8]) -> Option<Vec<(u32, Kind)>> {
    let mut said = Numbers(said);
    let (version, _) = said.version()?;
    said.of(if version == 0 { 2 } else { 4 })?;
    let one = |(_, said)| {
        let mut said = Numbers(said);
        let id = match said.version()?.0 {
            2 => said.u16()?,
            3 => said.u32()?,
            _ => return None,
        };
        said.u16()?;
        Some((id, said.kind()?))
    };
    Some(boxes(said.0).filter_map(one).collect())
}

fn places(said: &[u8]) -> Option<Vec<Place>> {
    let mut said = Numbers(said);
    let (version, _) = said.version()?;
    let (sizes, more) = (said.small()?, said.small()?);
    let (at_size, length_size, base_size) = (sizes >> 4, sizes & 15, more >> 4);
    let index_size = if version == 0 { 0 } else { more & 15 };
    if [at_size, length_size, base_size, index_size].iter().any(|size| !matches!(size, 0 | 4 | 8)) {
        return None;
    }
    let count = if version < 2 { said.u16()? } else { said.u32()? };
    let mut places = Vec::new();
    for _ in 0..count {
        let id = if version < 2 { said.u16()? } else { said.u32()? };
        let how = if version == 0 { 0 } else { said.u16()? & 15 };
        said.u16()?;
        let base = said.of(base_size)?;
        let mut parts = Vec::new();
        for _ in 0..said.u16()? {
            said.of(index_size)?;
            let at = base.checked_add(said.of(at_size)?)?;
            parts.push((at, said.of(length_size)?));
        }
        // One made of others isn't there itself.
        if how < 2 {
            places.push(Place { of: id, is_near: how == 1, parts });
        }
    }
    Some(places)
}

fn whose(said: &[u8]) -> Option<Vec<(u32, Vec<usize>)>> {
    let mut said = Numbers(said);
    let (version, flags) = said.version()?;
    let mut whose = Vec::new();
    for _ in 0..said.u32()? {
        let id = if version == 0 { said.u16()? } else { said.u32()? };
        let mut these = Vec::new();
        for _ in 0..said.small()? {
            let is_large = flags & 1 != 0;
            these.push(if is_large { said.u16()? as usize & 0x7fff } else { said.small()? & 0x7f });
        }
        whose.push((id, these));
    }
    Some(whose)
}

fn links(said: &[u8]) -> Option<Vec<(Kind, u32, Vec<u32>)>> {
    let mut said = Numbers(said);
    let size = if said.version()?.0 == 0 { 2 } else { 4 };
    let one = |(kind, said)| {
        let mut said = Numbers(said);
        let from = said.of(size)? as u32;
        let to = (0..said.u16()?).map(|_| Some(said.of(size)? as u32)).collect::<Option<_>>()?;
        Some((kind, from, to))
    };
    boxes(said.0).map(one).collect()
}

fn still<'a>(file: &'a [u8], meta: &'a [u8]) -> Option<Avif<'a>> {
    let items = Items::new(file, meta.get(4..)?)?;
    let mut main = Numbers(boxed(meta.get(4..)?, b"pitm")?);
    let main = if main.version()?.0 == 0 { main.u16()? } else { main.u32()? };
    let is_its = |id: &u32| items.links(*b"auxl", *id).any(|of| of == main) && items.is_seen(*id);
    let seen = items.kinds.iter().map(|it| it.0).find(is_its);
    let is_multiplied = seen.is_some_and(|seen| items.links(*b"prem", main).any(|it| it == seen));
    let colour = items.layer(main)?;
    let seen = seen.map_or(Some(None), |seen| items.layer(seen).map(Some))?;
    Some(Avif {
        frames: vec![Frame { colour, seen, lasts: Duration::ZERO }],
        look: Look { is_multiplied, ..look(items.about(main))? },
        times: Some(1),
    })
}

struct Track<'a> {
    id: u32,
    /// If it's what's seen of another.
    seen_of: Option<u32>,
    multiplied_by: Option<u32>,
    frames: Vec<(Range<usize>, Duration)>,
    look: Look,
    times: Option<u32>,
    file: &'a [u8],
}

impl<'a> Track<'a> {
    fn new(file: &'a [u8], track: &[u8]) -> Option<Self> {
        let table = within(track, &[b"mdia", b"minf", b"stbl"])?;
        let mut head = Numbers(boxed(track, b"tkhd")?);
        let large = |version| if version == 1 { 8 } else { 4 };
        let size = large(head.version()?.0);
        head.bytes(size * 2)?;
        let id = head.u32()?;
        head.u32()?;
        let length = head.of(size)?;
        let is_endless = length == u64::MAX >> (64 - size * 8);

        let mut clock = Numbers(within(track, &[b"mdia", b"mdhd"])?);
        let size = large(clock.version()?.0);
        clock.bytes(size * 2)?;
        let clock = clock.u32()?;

        let to = |kind| {
            let mut said = Numbers(boxed(boxed(track, b"tref")?, kind)?);
            said.u32()
        };
        let said = boxed(boxed(table, b"stsd")?.get(8..)?, b"av01")?;
        Some(Self {
            id,
            seen_of: to(b"auxl"),
            multiplied_by: to(b"prem"),
            frames: samples(file, table, clock)?,
            look: look(boxes(said.get(78..)?))?,
            times: match within(track, &[b"edts", b"elst"]) {
                Some(_) if is_endless => None,
                Some(edits) => times(edits, length)?,
                None => None,
            },
            file,
        })
    }

    fn layer(&self, at: usize) -> Option<Layer<'a>> {
        let data = &self.file[self.frames.get(at)?.0.clone()];
        Some(Layer { tiles: vec![Cow::Borrowed(data)], grid: None })
    }
}

/// How often one plays, all of it taking `length`.
fn times(edits: &[u8], length: u64) -> Option<Option<u32>> {
    let mut said = Numbers(edits);
    let (version, flags) = said.version()?;
    said.u32()?;
    let once = said.of(if version == 1 { 8 } else { 4 })?;
    let is_repeated = flags & 1 != 0 && once > 0;
    let times = if is_repeated { length.div_ceil(once).clamp(1, u32::MAX.into()) } else { 1 };
    Some(Some(times as u32))
}

/// Where each frame is and how long it lasts.
fn samples(file: &[u8], table: &[u8], clock: u32) -> Option<Vec<(Range<usize>, Duration)>> {
    let of = |kind| {
        let mut said = Numbers(boxed(table, kind)?);
        said.version()?;
        Some(said)
    };
    let mut sizes = of(b"stsz")?;
    let (same, count) = (sizes.u32()?, sizes.u32()?);
    if count == 0 || count > MOST_FRAMES || clock == 0 {
        return None;
    }
    let mut times = of(b"stts")?;
    times.u32()?;
    let mut time = (0, 0);
    let mut in_chunks = of(b"stsc")?;
    in_chunks.u32()?;
    let mut in_chunks = std::iter::from_fn(move || {
        let these = (in_chunks.u32()?, in_chunks.u32()?);
        in_chunks.u32()?;
        Some(these)
    })
    .peekable();
    let (mut chunks, size) = of(b"stco").map(|it| (it, 4)).or_else(|| Some((of(b"co64")?, 8)))?;
    chunks.u32()?;

    let mut frames = Vec::new();
    let mut in_this = 0;
    for chunk in 1.. {
        let mut at = chunks.of(size)?;
        if let Some((_, count)) = in_chunks.next_if(|it| it.0 == chunk) {
            in_this = count;
        }
        for _ in 0..in_this {
            let length = if same == 0 { sizes.u32()? } else { same };
            while time.0 == 0 {
                time = (times.u32()?, times.u32()?);
            }
            time.0 -= 1;
            let lasts = u64::from(time.1) * 1_000_000 / u64::from(clock);
            frames.push((part(file, at, length.into())?, Duration::from_micros(lasts)));
            at += u64::from(length);
            if frames.len() == count as usize {
                return Some(frames);
            }
        }
    }
    None
}

fn moving<'a>(file: &'a [u8], movie: &'a [u8]) -> Option<Avif<'a>> {
    let tracks = boxes(movie).filter(|it| it.0 == *b"trak");
    let tracks: Vec<Track<'_>> = tracks.filter_map(|it| Track::new(file, it.1)).collect();
    let main = tracks.iter().find(|it| it.seen_of.is_none())?;
    let seen = tracks.iter().find(|it| it.seen_of == Some(main.id));
    let frame = |(at, (_, lasts)): (usize, &(Range<usize>, Duration))| {
        let seen = seen.map_or(Some(None), |seen| seen.layer(at).map(Some))?;
        Some(Frame { colour: main.layer(at)?, seen, lasts: *lasts })
    };
    let is_multiplied = seen.is_some_and(|seen| main.multiplied_by == Some(seen.id));
    Some(Avif {
        frames: main.frames.iter().enumerate().map(frame).collect::<Option<_>>()?,
        look: Look { is_multiplied, ..main.look },
        times: main.times,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(name: &str) -> Vec<u8> {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/samples");
        std::fs::read(folder.join(name)).unwrap()
    }

    #[test]
    fn says_what_is_in_one() {
        let file = sample("tiles.avif");
        let it = Avif::new(&file).unwrap();
        let [Frame { colour, seen: Some(seen), .. }] = it.frames.as_slice() else { panic!() };
        assert_eq!(colour.grid, Some(Grid { columns: 2, width: 512, height: 256 }));
        assert_eq!((colour.tiles.len(), seen.tiles.len()), (4, 4));

        let file = sample("moves.avif");
        let it = Avif::new(&file).unwrap();
        assert_eq!((it.frames.len(), it.times), (3, None));
        assert!(it.frames.iter().all(|it| it.lasts == Duration::from_millis(200)));
        assert!(it.frames.iter().all(|it| it.seen.is_some()));
        assert_eq!(Avif::new(&sample("twice.avif")).unwrap().times, Some(2));
    }

    #[test]
    fn nothing_in_one_breaks_it() {
        for name in ["tiles.avif", "moves.avif", "cut.avif"] {
            let file = sample(name);
            // What's before the pictures themselves.
            let head = file.len().min(1500);
            for at in 0..head {
                drop(Avif::new(&file[..at]));
                for with in [0, 1, 0x7f, 0xff] {
                    let mut other = file.clone();
                    other[at] = with;
                    drop(Avif::new(&other));
                }
            }
        }
        assert!(Avif::new(b"").is_none() && Avif::new(&sample("h264.mp4")).is_none());
    }
}
