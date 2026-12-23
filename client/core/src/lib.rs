// Voicaw's client logic in Rust, compiled to WebAssembly and called from the React app
// (see Rust core in docs/client.md). Each module is a port of a JavaScript one, which stays as
// a thin wrapper so its importers don't change.

pub mod json;
pub mod link_cleaner;
pub mod post_quantum;
pub mod search;

use js_sys::{Array, Function, Reflect, RegExp};
use link_cleaner::{Param, ParamSpec, ParsedUrl, Pattern, Rule, Rules};
use wasm_bindgen::prelude::*;
use zeroize::Zeroizing;

#[wasm_bindgen]
extern "C" {
    // `RegExp(source, flags)`, throwing (an Err here) on a pattern that isn't valid.
    #[wasm_bindgen(catch, js_name = RegExp)]
    fn new_regexp(source: &str, flags: &str) -> Result<RegExp, JsValue>;

    // `new URL(text)`, throwing on what isn't a link.
    #[wasm_bindgen(js_name = URL)]
    type Url;
    #[wasm_bindgen(catch, constructor, js_class = "URL")]
    fn new(text: &str) -> Result<Url, JsValue>;
    #[wasm_bindgen(method, getter, js_class = "URL")]
    fn protocol(this: &Url) -> String;
    #[wasm_bindgen(method, getter, js_class = "URL")]
    fn hostname(this: &Url) -> String;
    #[wasm_bindgen(method, getter, js_class = "URL")]
    fn href(this: &Url) -> String;
}

impl Pattern for RegExp {
    fn test(&self, text: &str) -> bool {
        RegExp::test(self, text)
    }

    fn parse_url(text: &str) -> Option<ParsedUrl> {
        let url = Url::new(text).ok()?;
        Some(ParsedUrl { protocol: url.protocol(), hostname: url.hostname(), href: url.href() })
    }
}

fn get(object: &JsValue, key: &str) -> JsValue {
    Reflect::get(object, &JsValue::from_str(key)).unwrap_or(JsValue::UNDEFINED)
}

fn hosts(value: JsValue) -> Option<Vec<String>> {
    // Entries that aren't strings match no host.
    Array::is_array(&value).then(|| Array::from(&value).iter().filter_map(|d| d.as_string()).collect())
}

fn compile_rule(rule: &JsValue) -> Option<Rule<RegExp>> {
    if !rule.is_object() {
        return None;
    }
    let p = get(rule, "p").as_string()?;
    let param = match link_cleaner::parse_param(&p) {
        ParamSpec::Any => Param::Any,
        ParamSpec::Regex { source, flags } => Param::Regex(new_regexp(source, flags).ok()?),
        ParamSpec::Name(name) => Param::Name(name.to_owned()),
    };
    let url = match get(rule, "u").as_string() {
        Some(source) => Some(new_regexp(&source, "i").ok()?),
        None => None,
    };
    Some(Rule {
        exception: get(rule, "e").is_truthy(),
        param,
        hosts: hosts(get(rule, "h")),
        excluded: hosts(get(rule, "x")),
        url,
    })
}

/// Lists of rules as one ruleset, for `cleanLink` and `cleanLinksInText`.
#[wasm_bindgen]
pub struct LinkRules(Rules<RegExp>);

#[wasm_bindgen]
impl LinkRules {
    /// How many rules remove parameters (rules that don't make sense are skipped).
    #[wasm_bindgen(getter, js_name = removeCount)]
    pub fn remove_count(&self) -> usize {
        self.0.remove.len()
    }

    /// How many rules are exceptions.
    #[wasm_bindgen(getter, js_name = keepCount)]
    pub fn keep_count(&self) -> usize {
        self.0.keep.len()
    }
}

/// `lists` is an array of rule lists; anything in it that isn't an array is skipped.
#[wasm_bindgen(js_name = compileRules)]
pub fn compile_rules(lists: &Array) -> LinkRules {
    let mut rules = Rules::default();
    for list in lists.iter().filter(Array::is_array) {
        for rule in Array::from(&list).iter().filter_map(|rule| compile_rule(&rule)) {
            if rule.exception {
                rules.keep.push(rule)
            } else {
                rules.remove.push(rule)
            }
        }
    }
    LinkRules(rules)
}

#[wasm_bindgen(js_name = cleanLink)]
pub fn clean_link(text: &str, rules: &LinkRules) -> String {
    link_cleaner::clean_link(text, &rules.0).into_owned()
}

#[wasm_bindgen(js_name = cleanLinksInText)]
pub fn clean_links_in_text(text: &str, rules: &LinkRules) -> String {
    link_cleaner::clean_links_in_text(text, &rules.0).into_owned()
}

// ---------------------------------------------------------------- message search (search.rs)

// The page's folding of text that isn't plain ASCII (utils/messageSearch.js), set when that
// module loads.
struct PageFold(Function);

impl search::Page for PageFold {
    fn fold(&self, text: &str) -> String {
        let folded = self.0.call1(&JsValue::NULL, &JsValue::from_str(text));
        folded.ok().and_then(|v| v.as_string()).unwrap_or_default()
    }
}

/// Message search with the page's `fold(text)` (search.rs `Page`).
#[wasm_bindgen]
pub struct MessageSearch(PageFold);

#[wasm_bindgen]
impl MessageSearch {
    #[wasm_bindgen(constructor)]
    pub fn new(fold: Function) -> MessageSearch {
        MessageSearch(PageFold(fold))
    }

    /// Text as words, space separated.
    pub fn words(&self, text: &str) -> String {
        search::words(text, &self.0)
    }

    /// What the device keeps of a message to search it.
    #[wasm_bindgen(js_name = indexedWords)]
    pub fn indexed_words(&self, content: &str) -> String {
        search::indexed_words(content, &self.0)
    }

    /// `searchHas` and `indexedWords` at once: "<bits> <words>" (one string to hand over).
    pub fn index(&self, content: &str) -> String {
        format!("{} {}", search::search_has(content), search::indexed_words(content, &self.0))
    }

    /// `authors` and `mentions`: ids as strings.
    pub fn matcher(
        &self,
        content: &str,
        authors: Vec<String>,
        mentions: Vec<String>,
        has: u32,
        before: Option<f64>,
        after: Option<f64>,
    ) -> SearchMatcher {
        let mut matcher = search::Matcher::new(content, &self.0);
        matcher.authors = authors;
        mentions.iter().for_each(|id| matcher.mention(id));
        matcher.has = has;
        matcher.before = before;
        matcher.after = after;
        SearchMatcher(matcher)
    }
}

#[wasm_bindgen(js_name = searchText)]
pub fn search_text(content: &str) -> String {
    search::search_text(content)
}

#[wasm_bindgen(js_name = searchHas)]
pub fn search_has(content: &str) -> u32 {
    search::search_has(content)
}

#[wasm_bindgen]
pub struct SearchMatcher(search::Matcher);

#[wasm_bindgen]
impl SearchMatcher {
    pub fn test(&self, sender: &str, time: f64, text: &str, words: &str, has: u32) -> bool {
        self.0.matches(&search::Entry { sender, time, text, words, has })
    }

    /// Matching entries' places in a segment (search.rs `scan`); undefined if it isn't one.
    pub fn scan(&self, segment: &[u8]) -> Option<Vec<u32>> {
        self.0.scan(segment)
    }
}

/// [the words, key, value, key, value...]
#[wasm_bindgen(js_name = splitQuery)]
pub fn split_query(query: &str, keys: Vec<String>) -> Vec<String> {
    let (content, filters) = search::split_query(query, &keys);
    let filters = filters.into_iter().flat_map(|(key, value)| [key.to_owned(), value]);
    std::iter::once(content).chain(filters).collect()
}

/// [kind ("keys" or a filter), the prefix or value, start], or undefined.
#[wasm_bindgen(js_name = searchContext)]
pub fn search_context(before: &str, keys: Vec<String>) -> Option<Array> {
    let (context, start) = search::search_context(before, &keys)?;
    let (kind, text) = match &context {
        search::Context::Keys(prefix) => ("keys", prefix.as_str()),
        search::Context::Value(key, value) => (*key, *value),
    };
    Some(Array::of3(&kind.into(), &text.into(), &start.into()))
}

#[wasm_bindgen(js_name = quoteValue)]
pub fn quote_value(value: &str) -> String {
    search::quote_value(value).into_owned()
}

// ---------------------------------------------------------------- post_quantum.rs

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_namespace = crypto, js_name = getRandomValues)]
    fn fill_random(bytes: &mut [u8]) -> Result<(), JsValue>;
}

// (Secrets are taken as a Vec, not a slice, to wipe the copy wasm-bindgen made of them.)

#[wasm_bindgen(js_name = kemPublicKey)]
pub fn kem_public_key(seed: Vec<u8>) -> Result<Vec<u8>, JsError> {
    post_quantum::kem_public_key(&Zeroizing::new(seed)).ok_or_else(|| JsError::new("Invalid ML-KEM seed"))
}

/// The ciphertext (1088 bytes), then the secret (32).
#[wasm_bindgen(js_name = kemEncapsulate)]
pub fn kem_encapsulate(public_key: &[u8]) -> Result<Vec<u8>, JsValue> {
    let mut random = Zeroizing::new([0; 32]);
    fill_random(&mut *random)?;
    let mut made =
        post_quantum::kem_encapsulate(public_key, &random).ok_or_else(|| JsError::new("Invalid ML-KEM key"))?;
    Ok(std::mem::take(&mut *made))
}

#[wasm_bindgen(js_name = kemDecapsulate)]
pub fn kem_decapsulate(seed: Vec<u8>, ciphertext: &[u8]) -> Result<Vec<u8>, JsError> {
    let mut secret = post_quantum::kem_decapsulate(&Zeroizing::new(seed), ciphertext)
        .ok_or_else(|| JsError::new("Invalid ML-KEM seed or ciphertext"))?;
    Ok(std::mem::take(&mut *secret))
}

#[wasm_bindgen(js_name = dsaPublicKey)]
pub fn dsa_public_key(seed: Vec<u8>) -> Result<Vec<u8>, JsError> {
    post_quantum::dsa_public_key(&Zeroizing::new(seed)).ok_or_else(|| JsError::new("Invalid ML-DSA seed"))
}
