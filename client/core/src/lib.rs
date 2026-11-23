// Voicaw's client logic in Rust, compiled to WebAssembly and called from the React app
// (see Rust core in docs/client.md). Each module is a port of a JavaScript one, which stays as
// a thin wrapper so its importers don't change.

pub mod link_cleaner;

use js_sys::{Array, Reflect, RegExp};
use link_cleaner::{Param, ParamSpec, ParsedUrl, Pattern, Rule, Rules};
use wasm_bindgen::prelude::*;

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
