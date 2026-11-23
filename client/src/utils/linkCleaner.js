// Taking tracking parameters out of links (Settings → Privacy → Remove tracking from pasted
// links; services/linkRules.js decides which rules and when). The work is done by the Rust core
// (client/core/src/link_cleaner.rs, which describes the rule format); this keeps the functions'
// JavaScript shapes.
import core from '../core';

// Lists of rules as one ruleset (`cleanLink` and `cleanLinksInText` take it). Rules that
// don't make sense are skipped (`removeCount` and `keepCount` say how many are left).
export function compileRules(...lists) {
  return core.compileRules(lists);
}

// The link without its tracking parameters (unchanged if it has none, or isn't a link).
export function cleanLink(text, rules) {
  return core.cleanLink(text, rules);
}

// The text with every link in it cleaned (but those in code).
export function cleanLinksInText(text, rules) {
  if (typeof text !== 'string') return text;
  return core.cleanLinksInText(text, rules);
}
