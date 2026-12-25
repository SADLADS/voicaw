//! The colours of code: highlight.js's matching (its `core.js`, `_highlight`), so that every block looks as in today's
//! app. The grammars are its own.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::OnceLock;

use regress::Regex;

mod grammar;
#[cfg(test)]
mod tests;

use grammar::{Callback, Language, Mode, Number, Scopes, language};

/// A piece of code that's all the same, and what it is: from the outermost (`meta`, then `string`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub scopes: Vec<&'static str>,
}

/// None if the language isn't known, or its grammar gave up.
pub fn highlight(name: &str, code: &str) -> Option<Vec<Run>> {
    let (_, language) = language(name)?;
    // Markdown ends a block with a line's end that nobody typed. Grammars look for it.
    let code = format!("{code}\n");
    let done = Highlighting::new(language, &code, Vec::new()).run(true).ok()?;
    let mut runs: Vec<Run> = Vec::new();
    for run in done.runs {
        match runs.last_mut() {
            Some(last) if last.scopes == run.scopes => last.text.push_str(&run.text),
            _ => runs.push(run),
        }
    }
    // Without that line's end again, and any that a grammar thought it needed.
    let mut left = code.len() - 1;
    for run in &mut runs {
        run.text.truncate(left);
        left -= run.text.len();
    }
    runs.retain(|run| !run.text.is_empty());
    Some(runs)
}

/// It can't be this language, or the grammar went round in circles.
struct GaveUp;

#[derive(Clone)]
struct Found {
    at: Range<usize>,
    groups: Vec<Option<Range<usize>>>,
}

impl Found {
    fn of(found: &regress::Match) -> Self {
        Self { at: found.range(), groups: found.groups().collect() }
    }
}

/// What a match is of.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sort {
    Begin(Number),
    End,
    Illegal,
}

struct Done {
    runs: Vec<Run>,
    relevance: f64,
    /// The modes it was still in.
    modes: Vec<Number>,
}

struct Highlighting<'a> {
    language: &'static Language,
    code: &'a str,
    /// The modes it's in, from the language's own.
    modes: Vec<Number>,
    /// Where each regular expression was last looked for from, and found: it's there until that's passed.
    found: Vec<Option<(usize, Option<Found>)>>,
    /// Which of the mode's rules is next, when one before was passed over in the same place.
    next_rule: usize,
    resumes: bool,
    last: Option<(Sort, usize)>,
    waiting: String,
    runs: Vec<Run>,
    scopes: Vec<&'static str>,
    relevance: f64,
    /// How often each keyword was there: only the first ones say anything.
    hits: HashMap<String, usize>,
    /// What modes began with, for those that end the same.
    kept: HashMap<Number, Option<String>>,
    /// Languages in this one go on where they were.
    inside: HashMap<&'static str, Vec<Number>>,
}

const MOST_HITS: usize = 7;

impl<'a> Highlighting<'a> {
    fn new(language: &'static Language, code: &'a str, modes: Vec<Number>) -> Self {
        let modes = if modes.is_empty() { vec![0] } else { modes };
        let scopes = modes[1..].iter().filter_map(|mode| language.modes[*mode].scope.as_deref());
        Self {
            language,
            code,
            scopes: scopes.collect(),
            modes,
            found: vec![None; language.regexes()],
            next_rule: 0,
            resumes: false,
            last: None,
            waiting: String::new(),
            runs: Vec::new(),
            relevance: 0.,
            hits: HashMap::new(),
            kept: HashMap::new(),
            inside: HashMap::new(),
        }
    }

    fn top(&self) -> &'static Mode {
        &self.language.modes[self.modes.last().copied().unwrap_or(0)]
    }

    fn run(mut self, ignores_illegal: bool) -> Result<Done, GaveUp> {
        let mut index = 0;
        let mut rounds = 0;
        loop {
            rounds += 1;
            if !std::mem::take(&mut self.resumes) {
                self.next_rule = 0;
            }
            let Some((sort, found)) = self.find(index) else { break };
            self.waiting.push_str(&self.code[index..found.at.start]);
            index = self.take(sort, &found, ignores_illegal)?;
            if rounds > 100_000 && rounds > found.at.start * 3 {
                return Err(GaveUp);
            }
        }
        self.waiting.push_str(self.code.get(index..).unwrap_or_default());
        self.flush();
        Ok(Done { runs: self.runs, relevance: self.relevance, modes: self.modes })
    }

    /// The first of the top mode's rules from `from` on, the earliest in the text.
    fn find(&mut self, from: usize) -> Option<(Sort, Found)> {
        let mut found = self.first(self.next_rule, from);
        if self.next_rule != 0 && !found.as_ref().is_some_and(|(.., it)| it.at.start == from) {
            found = self.first(0, self.after(from));
        }
        let (position, sort, found) = found?;
        self.next_rule += position + 1;
        if self.next_rule == self.top().rules.len() {
            self.next_rule = 0;
        }
        Some((sort, found))
    }

    /// The place after the next character.
    fn after(&self, at: usize) -> usize {
        at + self.code.get(at..).and_then(|rest| rest.chars().next()).map_or(1, char::len_utf8)
    }

    /// With which it is, counted from `skipped`.
    fn first(&mut self, skipped: usize, from: usize) -> Option<(usize, Sort, Found)> {
        let mode = self.top();
        let rules = mode.rules.iter().map(|(regex, inside)| (*regex, Sort::Begin(*inside)));
        let rules = rules.chain(mode.stop.map(|regex| (regex, Sort::End)));
        let rules = rules.chain(mode.illegal.map(|regex| (regex, Sort::Illegal)));
        let mut best: Option<(usize, Sort, Number, usize)> = None;
        for (position, (regex, sort)) in rules.skip(skipped).enumerate() {
            let Some(start) = self.look(regex, from) else { continue };
            if best.is_none_or(|(.., earliest)| start < earliest) {
                best = Some((position, sort, regex, start));
                if start == from {
                    break;
                }
            }
        }
        let (position, sort, regex, _) = best?;
        let found = self.found[regex].as_ref()?.1.clone()?;
        Some((position, sort, found))
    }

    /// Where it's next.
    fn look(&mut self, number: Number, from: usize) -> Option<usize> {
        if from > self.code.len() {
            return None;
        }
        if let Some((looked, found)) = &self.found[number]
            && *looked <= from
        {
            match found {
                None => return None,
                Some(found) if found.at.start >= from => return Some(found.at.start),
                Some(_) => {}
            }
        }
        let regex = self.language.regex(number)?;
        let found = regex.find_from(self.code, from).next().map(|found| Found::of(&found));
        let start = found.as_ref().map(|found| found.at.start);
        self.found[number] = Some((from, found));
        start
    }

    /// Where it goes on.
    fn take(&mut self, sort: Sort, found: &Found, ignores_illegal: bool) -> Result<usize, GaveUp> {
        let Range { start, end } = found.at;
        let is_empty = start == end;
        // A mode of no width: it would go on for ever.
        if let Some((Sort::Begin(_), before)) = self.last
            && sort == Sort::End
            && before == start
            && is_empty
        {
            let after = self.after(start);
            self.waiting.push_str(self.code.get(start..after).unwrap_or_default());
            return Ok(after);
        }
        self.last = Some((sort, start));
        match sort {
            Sort::Begin(mode) => return Ok(self.begin(mode, found)),
            Sort::Illegal if !ignores_illegal => return Err(GaveUp),
            Sort::End => {
                if let Some(next) = self.end(found)? {
                    return Ok(next);
                }
            }
            Sort::Illegal if is_empty => {
                // Only a line's end is illegal so.
                self.waiting.push('\n');
                return Ok(self.after(start));
            }
            Sort::Illegal => {}
        }
        self.waiting.push_str(&self.code[start..end]);
        Ok(end)
    }

    fn group(&self, found: &Found, group: usize) -> Option<&'a str> {
        self.code.get(found.groups.get(group)?.clone()?)
    }

    fn begin(&mut self, number: Number, found: &Found) -> usize {
        let mode = &self.language.modes[number];
        let text = &self.code[found.at.clone()];
        let before = &self.code[..found.at.start];
        for callback in &mode.on {
            let is_passed_over = match callback {
                Callback::Keep => {
                    let first = self.group(found, 1).map(str::to_string);
                    self.kept.insert(number, first);
                    false
                }
                Callback::Kept => false,
                Callback::Start => !before.is_empty(),
                Callback::Dot => before.ends_with('.'),
                Callback::Tag => !is_tag(text, &self.code[found.at.end..]),
            };
            if is_passed_over {
                if self.next_rule == 0 {
                    let first = self.after(found.at.start).min(found.at.end);
                    self.waiting.push_str(&self.code[found.at.start..first]);
                    return self.after(found.at.start);
                }
                self.resumes = true;
                return found.at.start;
            }
        }
        if mode.skip {
            self.waiting.push_str(text);
        } else {
            if mode.exclude_begin {
                self.waiting.push_str(text);
            }
            self.flush();
            if !mode.return_begin && !mode.exclude_begin {
                self.waiting.push_str(text);
            }
        }
        self.enter(number, found);
        if mode.return_begin { found.at.start } else { found.at.end }
    }

    fn enter(&mut self, number: Number, found: &Found) {
        let mode = &self.language.modes[number];
        self.scopes.extend(mode.scope.as_deref());
        match &mode.begin {
            None => {}
            Some(Scopes::Whole(scope)) => {
                let text = std::mem::take(&mut self.waiting);
                self.write(&text, Some(scope));
            }
            Some(Scopes::Groups(groups)) => {
                self.write_groups(groups, found);
            }
        }
        self.modes.push(number);
    }

    /// Before the mode's entered, or left: what isn't anything itself is as in the one it's in.
    fn write_groups(&mut self, groups: &'static [(usize, String)], found: &Found) {
        for (group, scope) in groups {
            let text = self.group(found, *group).unwrap_or_default();
            if scope.is_empty() {
                self.waiting = text.to_string();
                self.write_words();
            } else {
                self.write(text, Some(scope));
            }
        }
        self.waiting.clear();
    }

    /// Which of the modes it's in ends here, by its place.
    fn ending(&self, found: &Found) -> Option<usize> {
        let rest = &self.code[found.at.start..];
        for (place, number) in self.modes.iter().enumerate().rev() {
            let mode = &self.language.modes[*number];
            let ends = mode.ends.and_then(|regex| self.language.regex(regex));
            let is_here = |regex: &Regex| regex.find(rest).is_some_and(|it| it.start() == 0);
            let is_same = || {
                mode.off != Some(Callback::Kept)
                    || self.kept.get(number).and_then(Option::as_deref) == self.group(found, 1)
            };
            if ends.is_some_and(is_here) && is_same() {
                let ends_parent =
                    |place: &usize| self.language.modes[self.modes[*place]].ends_parent;
                return (0..=place).rev().find(|place| *place == 0 || !ends_parent(place));
            }
            if !mode.ends_with_parent {
                return None;
            }
        }
        None
    }

    fn end(&mut self, found: &Found) -> Result<Option<usize>, GaveUp> {
        let Some(ending) = self.ending(found) else { return Ok(None) };
        let text = &self.code[found.at.clone()];
        let origin = self.top();
        match &origin.end {
            Some(Scopes::Whole(scope)) => {
                self.flush();
                self.write(text, Some(scope));
            }
            Some(Scopes::Groups(groups)) => {
                self.flush();
                self.write_groups(groups, found);
            }
            None if origin.skip => self.waiting.push_str(text),
            None => {
                if !origin.return_end && !origin.exclude_end {
                    self.waiting.push_str(text);
                }
                self.flush();
                if origin.exclude_end {
                    self.waiting.push_str(text);
                }
            }
        }
        let starts = self.language.modes[self.modes[ending]].starts;
        while self.modes.len() > ending {
            let mode = self.top();
            if mode.scope.is_some() {
                self.scopes.pop();
            }
            if !mode.skip && mode.sub.is_none() {
                self.relevance += mode.relevance();
            }
            self.modes.pop();
        }
        if self.modes.is_empty() {
            return Err(GaveUp);
        }
        if let Some(starts) = starts {
            self.enter(starts, found);
        }
        Ok(Some(if origin.return_end { found.at.start } else { found.at.end }))
    }

    fn write(&mut self, text: &str, scope: Option<&'static str>) {
        if !text.is_empty() {
            let scopes = self.scopes.iter().copied().chain(scope).collect();
            self.runs.push(Run { text: text.to_string(), scopes });
        }
    }

    /// What's been waiting is the top mode's.
    fn flush(&mut self) {
        match &self.top().sub {
            Some(languages) => self.write_inside(languages),
            None => self.write_words(),
        }
        self.waiting.clear();
    }

    fn write_words(&mut self) {
        let waiting = std::mem::take(&mut self.waiting);
        let mode = self.top();
        let regex = mode.word.and_then(|word| self.language.regex(word));
        let (Some(keywords), Some(regex)) = (mode.words, regex) else {
            return self.write(&waiting, None);
        };
        let keywords = &self.language.keywords[keywords];
        let mut written = 0;
        for found in regex.find_iter(&waiting) {
            let text = &waiting[found.range()];
            let word = if self.language.any_case { text.to_lowercase() } else { text.to_string() };
            let Some((kind, score)) = keywords.get(&word) else { continue };
            let hits = self.hits.entry(word).or_default();
            *hits += 1;
            if *hits <= MOST_HITS {
                self.relevance += score;
            }
            if !kind.starts_with('_') {
                self.write(&waiting[written..found.start()], None);
                self.write(text, Some(kind));
                written = found.end();
            }
        }
        self.write(&waiting[written..], None);
    }

    fn write_inside(&mut self, languages: &'static [String]) {
        let waiting = std::mem::take(&mut self.waiting);
        if waiting.is_empty() {
            return;
        }
        let done = if self.top().auto {
            guess(&waiting, languages)
        } else {
            let known = languages.first().and_then(|name| language(name));
            let Some((name, inside)) = known else { return self.write(&waiting, None) };
            let modes = self.inside.remove(name).unwrap_or_default();
            let done = Highlighting::new(inside, &waiting, modes).run(true);
            done.ok().inspect(|done| {
                self.inside.insert(name, done.modes.clone());
            })
        };
        let Some(done) = done else { return self.write(&waiting, None) };
        if self.top().relevance() > 0. {
            self.relevance += done.relevance;
        }
        for mut run in done.runs {
            run.scopes.splice(0..0, self.scopes.iter().copied());
            self.runs.push(run);
        }
    }
}

/// As the language it looks most like. None: as plain text.
fn guess(code: &str, languages: &[String]) -> Option<Done> {
    let known = languages.iter().filter_map(|name| language(name));
    let tried = known.filter(|(_, language)| !language.no_auto).filter_map(|(name, language)| {
        let done = Highlighting::new(language, code, Vec::new()).run(false).ok()?;
        Some((name, language, done))
    });
    let mut tried: Vec<_> = tried.filter(|(.., done)| done.relevance > 0.).collect();
    tried.sort_by(|(a, first, one), (b, second, other)| {
        let by_relevance = other.relevance.total_cmp(&one.relevance);
        by_relevance.then_with(|| {
            if first.superset.as_deref() == Some(b) {
                Ordering::Greater
            } else if second.superset.as_deref() == Some(a) {
                Ordering::Less
            } else {
                Ordering::Equal
            }
        })
    });
    tried.into_iter().next().map(|(.., done)| done)
}

/// Whether `<name` begins a tag in JavaScript, and isn't of a type (`isTrulyOpeningTag`).
fn is_tag(found: &str, after: &str) -> bool {
    static TYPE: OnceLock<Option<Regex>> = OnceLock::new();
    if after.starts_with(['<', ',']) {
        return false;
    }
    if after.starts_with('>') && !after.contains(&format!("</{}", &found[1..])) {
        return false;
    }
    let regex = TYPE.get_or_init(|| Regex::new(r"^(?:\s*=|\s+extends\s+)").ok());
    !regex.as_ref().is_some_and(|regex| regex.find(after).is_some())
}
