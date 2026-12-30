//! A book's stylesheets: which rules there are, and which of them are for an element. Nothing in them can fetch anything:
//! whatever has an address in it isn't known here (`sanitizeCss` in `sanitize.js` takes those out).

use std::cell::Cell;
use std::collections::HashMap;

use cssparser::{
    AtRuleParser, CowRcStr, DeclarationParser, ParseError, Parser, ParserState,
    QualifiedRuleParser, RuleBodyItemParser, RuleBodyParser, StyleSheetParser, Token,
    match_ignore_ascii_case, parse_important, parse_nth,
};

use super::page::{At, Page};
use super::style::{Property, properties};

type Broken = ParseError<()>;

fn broken() -> Broken {
    ParseError::custom(())
}

/// How much one of these counts for more than another.
type Weight = u32;
const ID: Weight = 1 << 20;
const CLASS: Weight = 1 << 10;
const TAG: Weight = 1;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Beside {
    /// Somewhere around it.
    Around,
    Parent,
    /// The one right before it.
    Next,
    Before,
}

#[derive(Debug)]
enum Test {
    Tag(String),
    Id(String),
    Class(String),
    Attribute {
        name: String,
        is: Is,
        value: String,
    },
    Nth {
        step: i32,
        first: i32,
        from_end: bool,
        of_type: bool,
    },
    Empty,
    Link,
    Not(Vec<Selector>),
    Any(Vec<Selector>),
    /// What's never so here: `:hover`, `::before`.
    Never,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Is {
    There,
    Equal,
    Word,
    /// Or it with a dash after it.
    Language,
    Start,
    End,
    Inside,
}

/// From its end to its start: each with how the next one is to it.
#[derive(Debug)]
struct Selector {
    parts: Vec<(Vec<Test>, Beside)>,
    weight: Weight,
}

struct Rule {
    selector: Selector,
    /// In `Sheet::said`.
    says: usize,
}

/// What a declaration says, and whether it's `!important`.
pub type Said = (Property, bool);

#[derive(Default)]
pub struct Sheet {
    rules: Vec<Rule>,
    said: Vec<Vec<Said>>,
    /// Which rules can be for an element, by what the last part of theirs asks for: `#id`, `.class` or `tag`; empty: any.
    by: HashMap<String, Vec<usize>>,
}

/// Why something isn't so, which is why it needn't be looked at again from other places: without that, one short rule
/// could keep it busy for days.
#[derive(Clone, Copy, PartialEq)]
enum Fits {
    Yes,
    NotHere,
    /// Nor for any beside it.
    NotBeside,
    /// Nor for any around it.
    Never,
}

/// The page, as the rules see it: what's around `root` isn't there, and it's a `div` with this class.
pub struct Seen<'a> {
    page: &'a Page,
    root: At,
    class: &'a str,
    /// The elements in each.
    inside: HashMap<At, Vec<At>>,
    places: HashMap<At, Places>,
    /// How often something may still be looked at: after that no rule is for anything.
    left: Cell<u32>,
}

/// Far more than books need, and done in a few seconds: a large sheet for a large page would take days.
const MOST_LOOKS: u32 = 50_000_000;

/// How many elements are before one and after it, in what they're in.
#[derive(Clone, Copy, Default)]
struct Places {
    before: usize,
    after: usize,
    /// Only those of its name.
    alike_before: usize,
    alike_after: usize,
}

impl<'a> Seen<'a> {
    pub fn new(page: &'a Page, root: At, class: &'a str) -> Self {
        let (mut inside, mut places) = (HashMap::new(), HashMap::new());
        for parent in page.inside(root) {
            let all: Vec<_> = page.elements(parent).collect();
            if all.is_empty() {
                continue;
            }
            let mut alike: HashMap<&str, usize> = HashMap::new();
            for (before, at) in all.iter().enumerate() {
                let alike = alike.entry(page.name(*at)).or_default();
                let after = all.len() - before - 1;
                places.insert(*at, Places { before, after, alike_before: *alike, alike_after: 0 });
                *alike += 1;
            }
            for at in &all {
                if let Some(place) = places.get_mut(at) {
                    place.alike_after = alike[page.name(*at)] - place.alike_before - 1;
                }
            }
            inside.insert(parent, all);
        }
        Self { page, root, class, inside, places, left: Cell::new(MOST_LOOKS) }
    }
    fn name(&self, at: At) -> &str {
        if at == self.root { "div" } else { self.page.name(at) }
    }

    fn attribute(&self, at: At, name: &str) -> Option<&str> {
        match name {
            "class" if at == self.root => Some(self.page.attribute(at, name).unwrap_or(self.class)),
            _ if at == self.root => None,
            _ => self.page.attribute(at, name),
        }
    }

    fn is_class(&self, at: At, class: &str) -> bool {
        let is_in = |all: &str| all.split_ascii_whitespace().any(|one| one == class);
        self.attribute(at, "class").is_some_and(is_in) || at == self.root && class == self.class
    }

    fn parent(&self, at: At) -> Option<At> {
        self.page.node(at).parent.filter(|_| at != self.root)
    }

    fn places(&self, at: At) -> Places {
        self.places.get(&at).copied().unwrap_or_default()
    }

    /// Those before it, the nearest first.
    fn before(&self, at: At) -> impl Iterator<Item = At> {
        let all = self.parent(at).and_then(|parent| self.inside.get(&parent));
        let before = all.map_or(&[][..], |all| &all[..self.places(at).before]);
        before.iter().rev().copied()
    }

    fn passes(&self, at: At, test: &Test) -> bool {
        match test {
            Test::Tag(tag) => self.name(at).eq_ignore_ascii_case(tag),
            Test::Id(id) => self.attribute(at, "id") == Some(id),
            Test::Class(class) => self.is_class(at, class),
            Test::Attribute { name, is, value } => {
                let Some(there) = self.attribute(at, name) else { return false };
                let is_any = !value.is_empty();
                match is {
                    Is::There => true,
                    Is::Equal => there == value,
                    Is::Word => there.split_ascii_whitespace().any(|one| one == value),
                    Is::Language => there
                        .strip_prefix(value.as_str())
                        .is_some_and(|rest| rest.is_empty() || rest.starts_with('-')),
                    Is::Start => is_any && there.starts_with(value.as_str()),
                    Is::End => is_any && there.ends_with(value.as_str()),
                    Is::Inside => is_any && there.contains(value.as_str()),
                }
            }
            Test::Nth { step, first, from_end, of_type } => {
                let places = self.places(at);
                let beside = match (from_end, of_type) {
                    (false, false) => places.before,
                    (true, false) => places.after,
                    (false, true) => places.alike_before,
                    (true, true) => places.alike_after,
                };
                let past = beside as i64 + 1 - i64::from(*first);
                match i64::from(*step) {
                    0 => past == 0,
                    step => past % step == 0 && past / step >= 0,
                }
            }
            Test::Empty => !self.inside.contains_key(&at) && self.page.text(at).is_empty(),
            Test::Link => self.name(at) == "a" && self.attribute(at, "href").is_some(),
            Test::Not(all) => !all.iter().any(|one| self.fits(at, one)),
            Test::Any(all) => all.iter().any(|one| self.fits(at, one)),
            Test::Never => false,
        }
    }

    fn fits(&self, at: At, selector: &Selector) -> bool {
        self.fits_from(at, &selector.parts) == Fits::Yes
    }

    fn fits_from(&self, at: At, parts: &[(Vec<Test>, Beside)]) -> Fits {
        let Some(((tests, beside), rest)) = parts.split_first() else { return Fits::Yes };
        self.left.set(self.left.get().saturating_sub(1));
        if self.left.get() == 0 {
            return Fits::Never;
        }
        if !tests.iter().all(|test| self.passes(at, test)) {
            return Fits::NotHere;
        }
        if rest.is_empty() {
            return Fits::Yes;
        }
        match beside {
            Beside::Parent => match self.parent(at) {
                Some(parent) => match self.fits_from(parent, rest) {
                    Fits::NotBeside => Fits::NotHere,
                    fits => fits,
                },
                None => Fits::Never,
            },
            Beside::Around => {
                let mut one = at;
                while let Some(parent) = self.parent(one) {
                    let fits = self.fits_from(parent, rest);
                    if matches!(fits, Fits::Yes | Fits::Never) {
                        return fits;
                    }
                    one = parent;
                }
                Fits::Never
            }
            Beside::Next => match self.before(at).next() {
                Some(before) => self.fits_from(before, rest),
                None => Fits::NotBeside,
            },
            Beside::Before => {
                for before in self.before(at) {
                    let fits = self.fits_from(before, rest);
                    if fits != Fits::NotHere {
                        return fits;
                    }
                }
                Fits::NotBeside
            }
        }
    }
}

impl Sheet {
    pub fn read(css: &str) -> Self {
        let mut reads = Reads { sheet: Self::default() };
        let mut parser = Parser::new(css);
        // What can't be read is left out.
        StyleSheetParser::new(&mut parser, &mut reads).for_each(drop);
        let mut sheet = reads.sheet;
        for (at, rule) in sheet.rules.iter().enumerate() {
            let tests = rule.selector.parts.first().map_or(&[][..], |(tests, _)| tests);
            let of = |test: &Test| match test {
                Test::Id(id) => Some((0, format!("#{id}"))),
                Test::Class(class) => Some((1, format!(".{class}"))),
                Test::Tag(tag) => Some((2, tag.to_ascii_lowercase())),
                _ => None,
            };
            let key = tests.iter().filter_map(of).min().map_or_else(String::new, |(_, key)| key);
            sheet.by.entry(key).or_default().push(at);
        }
        sheet
    }

    /// What it says of an element, each with how much that counts for.
    pub fn of<'a>(&'a self, seen: &Seen<'_>, at: At) -> Vec<(Weight, &'a [Said])> {
        let classes = seen.attribute(at, "class").unwrap_or_default().split_ascii_whitespace();
        let mut keys: Vec<_> = classes.map(|class| format!(".{class}")).collect();
        if at == seen.root {
            keys.push(format!(".{}", seen.class));
        }
        keys.sort_unstable();
        keys.dedup();
        keys.extend(seen.attribute(at, "id").map(|id| format!("#{id}")));
        keys.extend([seen.name(at).to_ascii_lowercase(), String::new()]);
        let rules = keys.iter().filter_map(|key| self.by.get(key)).flatten();
        let mut rules: Vec<_> =
            rules.copied().filter(|rule| seen.fits(at, &self.rules[*rule].selector)).collect();
        rules.sort_unstable();
        let says = |rule: usize| {
            let rule = &self.rules[rule];
            (rule.selector.weight, self.said[rule.says].as_slice())
        };
        rules.into_iter().map(says).collect()
    }
}

struct Reads {
    sheet: Sheet,
}

impl<'i> QualifiedRuleParser<'i> for Reads {
    type Prelude = Vec<Selector>;
    type QualifiedRule = ();
    type Error = ();

    fn parse_prelude(&mut self, input: &mut Parser<'i>) -> Result<Vec<Selector>, Broken> {
        selectors(input, 0)
    }

    fn parse_block(
        &mut self,
        selectors: Vec<Selector>,
        _: &ParserState,
        input: &mut Parser<'i>,
    ) -> Result<(), Broken> {
        let says = self.sheet.said.len();
        self.sheet.said.push(declarations(input));
        self.sheet.rules.extend(selectors.into_iter().map(|selector| Rule { selector, says }));
        Ok(())
    }
}

impl<'i> AtRuleParser<'i> for Reads {
    /// Whether what's in it counts.
    type Prelude = bool;
    type AtRule = ();
    type Error = ();

    fn parse_prelude(
        &mut self,
        name: CowRcStr<'i>,
        input: &mut Parser<'i>,
    ) -> Result<bool, Broken> {
        if !name.eq_ignore_ascii_case("media") {
            return Err(broken());
        }
        // Only for any screen: what depends on how large that is, or on what the reader is, isn't for this one.
        let is_ours = |input: &mut Parser<'i>| -> Result<bool, Broken> {
            let _ = input.try_parse(|input| input.expect_ident_matching("only"));
            let is_ours = input.try_parse(|input| {
                let medium = input.expect_ident_cloned()?;
                let is_ours = ["all", "screen"].iter().any(|it| medium.eq_ignore_ascii_case(it));
                input.expect_exhausted().map(|()| is_ours)
            });
            while input.next().is_ok() {}
            Ok(is_ours.unwrap_or(false))
        };
        let is_empty = input.is_exhausted();
        Ok(is_empty || input.parse_comma_separated(is_ours)?.contains(&true))
    }

    fn parse_block(
        &mut self,
        is_ours: bool,
        _: &ParserState,
        input: &mut Parser<'i>,
    ) -> Result<(), Broken> {
        if is_ours {
            RuleBodyParser::new(input, self).for_each(drop);
        }
        Ok(())
    }
}

impl<'i> DeclarationParser<'i> for Reads {
    type Declaration = ();
    type Error = ();
}

impl<'i> RuleBodyItemParser<'i, (), ()> for Reads {
    fn parse_declarations(&self) -> bool {
        false
    }

    fn parse_qualified(&self) -> bool {
        true
    }
}

/// What's in a rule, or in a `style`.
struct Says(Vec<Said>);

impl<'i> DeclarationParser<'i> for Says {
    type Declaration = ();
    type Error = ();

    fn parse_value(
        &mut self,
        name: CowRcStr<'i>,
        input: &mut Parser<'i>,
        _: &ParserState,
    ) -> Result<(), Broken> {
        let mut said = Vec::new();
        properties(&name, input, &mut said).map_err(|()| broken())?;
        let is_important = input.try_parse(parse_important).is_ok();
        input.expect_exhausted()?;
        self.0.extend(said.into_iter().map(|one| (one, is_important)));
        Ok(())
    }
}

impl<'i> AtRuleParser<'i> for Says {
    type Prelude = ();
    type AtRule = ();
    type Error = ();
}

impl<'i> QualifiedRuleParser<'i> for Says {
    type Prelude = ();
    type QualifiedRule = ();
    type Error = ();
}

impl<'i> RuleBodyItemParser<'i, (), ()> for Says {
    fn parse_declarations(&self) -> bool {
        true
    }

    fn parse_qualified(&self) -> bool {
        false
    }
}

fn declarations(input: &mut Parser<'_>) -> Vec<Said> {
    let mut says = Says(Vec::new());
    RuleBodyParser::new(input, &mut says).for_each(drop);
    says.0
}

/// Of an element's own `style`.
pub fn style(css: &str) -> Vec<Said> {
    declarations(&mut Parser::new(css))
}

/// `depth`: how many `:not(`s it's in.
fn selectors<'i>(input: &mut Parser<'i>, depth: usize) -> Result<Vec<Selector>, Broken> {
    input.parse_comma_separated(|input| selector(input, depth))
}

fn selector<'i>(input: &mut Parser<'i>, depth: usize) -> Result<Selector, Broken> {
    let mut parts: Vec<(Vec<Test>, Beside)> = Vec::new();
    let mut weight = 0;
    input.skip_whitespace();
    loop {
        let tests = compound(input, depth, &mut weight)?;
        parts.push((tests, Beside::Around));
        let mut beside = None;
        loop {
            let start = input.state();
            match input.next_including_whitespace() {
                Err(_) => {
                    // Each has how the one before it is to it, once they're turned round.
                    let mut between: Vec<_> = parts.iter().map(|part| part.1).collect();
                    between.rotate_right(1);
                    parts.iter_mut().zip(between).for_each(|(part, it)| part.1 = it);
                    parts.reverse();
                    return match beside {
                        None | Some(Beside::Around) => Ok(Selector { parts, weight }),
                        _ => Err(broken()),
                    };
                }
                Ok(Token::WhiteSpace(_)) => beside = beside.or(Some(Beside::Around)),
                Ok(Token::Delim(c @ ('>' | '+' | '~'))) => {
                    let c = *c;
                    if !matches!(beside, None | Some(Beside::Around)) {
                        return Err(broken());
                    }
                    beside = Some(match c {
                        '>' => Beside::Parent,
                        '+' => Beside::Next,
                        _ => Beside::Before,
                    });
                }
                Ok(_) => {
                    input.reset(&start);
                    break;
                }
            }
        }
        match (beside, parts.last_mut()) {
            (Some(beside), Some(part)) => part.1 = beside,
            _ => return Err(broken()),
        }
    }
}

fn compound<'i>(
    input: &mut Parser<'i>,
    depth: usize,
    weight: &mut Weight,
) -> Result<Vec<Test>, Broken> {
    let mut tests = Vec::new();
    let mut is_any = false;
    loop {
        let start = input.state();
        let token = match input.next_including_whitespace() {
            Ok(token) => token.clone(),
            Err(_) => break,
        };
        match token {
            Token::Ident(tag) if !is_any => {
                *weight += TAG;
                tests.push(Test::Tag(tag.to_string()));
            }
            Token::Delim('*') if !is_any => {}
            Token::IDHash(id) => {
                *weight += ID;
                tests.push(Test::Id(id.to_string()));
            }
            Token::Delim('.') => {
                *weight += CLASS;
                tests.push(Test::Class(input.expect_ident()?.to_string()));
            }
            Token::SquareBracketBlock => {
                *weight += CLASS;
                tests.push(input.parse_nested_block(attribute)?);
            }
            Token::Colon => tests.push(pseudo(input, depth, weight)?),
            _ => {
                input.reset(&start);
                break;
            }
        }
        is_any = true;
    }
    if is_any { Ok(tests) } else { Err(broken()) }
}

fn attribute<'i>(input: &mut Parser<'i>) -> Result<Test, Broken> {
    let name = input.expect_ident()?.to_string();
    let is = match input.next() {
        Err(_) => return Ok(Test::Attribute { name, is: Is::There, value: String::new() }),
        Ok(Token::Delim('=')) => Is::Equal,
        Ok(Token::IncludeMatch) => Is::Word,
        Ok(Token::DashMatch) => Is::Language,
        Ok(Token::PrefixMatch) => Is::Start,
        Ok(Token::SuffixMatch) => Is::End,
        Ok(Token::SubstringMatch) => Is::Inside,
        Ok(_) => return Err(broken()),
    };
    let value = input.expect_ident_or_string()?.to_string();
    // In capital letters or not is all the same here.
    let _ = input.try_parse(|input| input.expect_ident().cloned());
    Ok(Test::Attribute { name, is, value })
}

fn pseudo<'i>(input: &mut Parser<'i>, depth: usize, weight: &mut Weight) -> Result<Test, Broken> {
    const DEEPEST: usize = 4;
    let nth = |first, from_end, of_type| Test::Nth { step: 0, first, from_end, of_type };
    let token = input.next_including_whitespace()?.clone();
    match token {
        Token::Ident(name) => {
            *weight += CLASS;
            Ok(match_ignore_ascii_case! { &name,
                "first-child" => nth(1, false, false),
                "last-child" => nth(1, true, false),
                "first-of-type" => nth(1, false, true),
                "last-of-type" => nth(1, true, true),
                "only-child" => Test::Any(vec![Selector { weight: 0, parts: vec![(vec![nth(1, false, false), nth(1, true, false)], Beside::Around)] }]),
                "empty" => Test::Empty,
                "link" | "any-link" => Test::Link,
                "hover" | "active" | "focus" | "visited" | "target" | "root" | "before" | "after"
                | "first-line" | "first-letter" | "focus-within" | "focus-visible" => Test::Never,
                _ => return Err(broken()),
            })
        }
        // `::before`: something of an element's, not one.
        Token::Colon => {
            if input.try_parse(|input| input.expect_ident().cloned()).is_err() {
                input.expect_function()?;
                input.parse_nested_block(|input| -> Result<(), Broken> {
                    while input.next().is_ok() {}
                    Ok(())
                })?;
            }
            Ok(Test::Never)
        }
        Token::Function(name) => {
            let name = name.to_ascii_lowercase();
            input.parse_nested_block(|input| match name.as_str() {
                "nth-child" | "nth-last-child" | "nth-of-type" | "nth-last-of-type" => {
                    *weight += CLASS;
                    let (step, first) = parse_nth(input)?;
                    let (from_end, of_type) = (name.contains("last"), name.ends_with("type"));
                    Ok(Test::Nth { step, first, from_end, of_type })
                }
                "not" | "is" | "where" if depth < DEEPEST => {
                    let all = selectors(input, depth + 1)?;
                    if name != "where" {
                        *weight += all.iter().map(|one| one.weight).max().unwrap_or(0);
                    }
                    Ok(if name == "not" { Test::Not(all) } else { Test::Any(all) })
                }
                _ => Err(broken()),
            })
        }
        _ => Err(broken()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The ids of the elements that a selector is for.
    fn chosen(page: &str, selector: &str) -> Vec<String> {
        let page = Page::read(page);
        let root = page.named("body").next().unwrap();
        let sheet = Sheet::read(&format!("{selector} {{ font-weight: bold }}"));
        let seen = Seen::new(&page, root, "epub-body");
        let is_chosen = |at: &At| !page.name(*at).is_empty() && !sheet.of(&seen, *at).is_empty();
        let id = |at: At| page.attribute(at, "id").unwrap_or("body").to_owned();
        page.inside(root).filter(is_chosen).map(id).collect()
    }

    #[test]
    fn rules_are_for_what_they_say() {
        let page = "<html><body class='b'><div id='1' class='x y'><p id='2' title='one two'>a</p><p id='3' lang='en-GB'><b id='4'>b</b></p><i id='5'/></div><p id='6'><a id='7' href='#'/><a id='8'/></p></body></html>";
        for (selector, ids) in [
            ("p", "2 3 6"),
            ("P", "2 3 6"),
            ("div p", "2 3 6"),
            ("div div p", "2 3"),
            // Names don't start with a number.
            (".x > p, #7", ""),
            (".x > p, a:link", "2 3 7"),
            (".x.y", "1"),
            (".b > *", "1 6"),
            (".epub-body > p", "6"),
            ("body p", ""),
            ("html p", ""),
            ("p + p", "3"),
            ("p ~ i", "5"),
            ("p + i b", ""),
            ("p b", "4"),
            ("*:not(p):not(.x)", "body 4 5 7 8"),
            ("p:first-child", "2"),
            ("p:last-of-type", "3 6"),
            ("p:nth-child(2n)", "3 6"),
            ("a:nth-last-child(-n+1)", "8"),
            ("[title~=two], [lang|=en], [id^='7']", "2 3 7"),
            ("[href]", "7"),
            ("i:empty", "5"),
            ("p:hover, p::before", ""),
            ("p:only-child", ""),
            (":is(b, i)", "4 5"),
            ("p:nonsense, b", ""),
            ("p >", ""),
            ("> p", ""),
        ] {
            let expected: Vec<_> = ids.split_whitespace().collect();
            assert_eq!(chosen(page, selector), expected, "{selector}");
        }
    }

    #[test]
    fn what_cant_be_read_is_left_out_alone() {
        let said = |css: &str| Sheet::read(css).said.iter().map(Vec::len).collect::<Vec<_>>();
        assert_eq!(
            said("p { colour: x; font-weight: bold; font-style: ital } q { font-weight: bold"),
            [1, 1]
        );
        assert_eq!(
            said(
                "p { background: url(https://x/a.png) } @import url(x.css); @font-face { font-weight: bold }"
            ),
            [0]
        );
        assert_eq!(
            said(
                "@media screen, print { p { font-weight: bold } } @media print { p { } } @media (min-width: 1px) { p { } }"
            ),
            [1]
        );
        assert_eq!(said("@media amzn-kf8 { p { } } @media only screen { p { } q { } }"), [0, 0]);
        assert!(
            style("font-weight: bold !important; font-style: italic")
                .iter()
                .map(|it| it.1)
                .eq([true, false])
        );
    }

    #[test]
    fn however_much_there_is_it_ends() {
        let page = Page::read(&format!("<body>{}", "<i></i><b></b>".repeat(20)));
        let root = page.named("body").next().unwrap();
        let sheet = Sheet::read("* { font-weight: bold }");
        let seen = Seen::new(&page, root, "x");
        seen.left.set(11);
        let bold = page.inside(root).filter(|at| !sheet.of(&seen, *at).is_empty()).count();
        assert_eq!(bold, 10);
    }

    /// Each of these would take years if every way were tried.
    #[test]
    fn no_rule_keeps_it_busy() {
        let page = format!("<body>{}<p id='x'/>", "<div>".repeat(400));
        let around = format!("b {} p", "div ".repeat(60));
        assert!(chosen(&page, &around).is_empty());
        let page = format!("<body><section>{}<p id='x'/>", "<i></i>".repeat(400));
        let beside = format!("b ~ {} p", "i ~ ".repeat(60));
        assert!(chosen(&page, beside.trim_end_matches(" p")).is_empty());
        let deep = format!("{}p{}", ":not(".repeat(5000), ")".repeat(5000));
        assert!(chosen("<body><p id='x'/>", &deep).is_empty());
    }
}
