//! Plain-language definitions for specific technical concepts.
use super::{overlaps, protected_ranges, sentence_ranges, words, Word};
use std::{collections::HashSet, ops::Range};

struct Definition {
    term: &'static [&'static str],
    gloss: &'static str,
}

// References for terms: https://developers.google.com/machine-learning/glossary
// and https://csrc.nist.gov/glossary. Keep more specific entries before shorter
// entries that share the same opening.
const GLOSSARY: &[Definition] = &[
    definition(
        &["adversarial", "robustness"],
        "the ability to maintain performance under deliberately crafted attacks",
    ),
    definition(
        &["adversarial", "training"],
        "training a model with deliberately altered examples to make it more resistant to attacks",
    ),
    definition(
        &["federated", "training"],
        "a way to build a shared model while each site keeps its own data",
    ),
    definition(
        &["federated", "learning"],
        "a way to build a shared model while each site keeps its own data",
    ),
    definition(
        &["concept", "drift"],
        "a change over time in how inputs relate to the outcome",
    ),
    definition(
        &["data", "drift"],
        "a change over time in the kinds of inputs a model receives",
    ),
    definition(
        &["data", "leakage"],
        "the use of information in training or testing that a model lacks at prediction time",
    ),
    definition(
        &["label", "leakage"],
        "the answer a model is meant to predict being revealed by its inputs",
    ),
    definition(
        &["leakage", "screening"],
        "checking for information that gives a model an unfair shortcut during evaluation",
    ),
    definition(
        &["class", "imbalance"],
        "uneven numbers of examples across categories",
    ),
    definition(
        &["attack", "surface"],
        "the points open to attacks on a system",
    ),
    definition(
        &["privilege", "escalation"],
        "gaining permissions beyond those originally granted",
    ),
    definition(
        &["false", "positive", "rate"],
        "the share of genuinely negative cases incorrectly flagged as positive",
    ),
    definition(
        &["false", "negative", "rate"],
        "the share of genuinely positive cases incorrectly classified as negative",
    ),
    definition(
        &["false-positive", "rate"],
        "the share of genuinely negative cases incorrectly flagged as positive",
    ),
    definition(
        &["false-negative", "rate"],
        "the share of genuinely positive cases incorrectly classified as negative",
    ),
    definition(
        &["false", "positives"],
        "negative cases incorrectly flagged as positive",
    ),
    definition(
        &["false", "negatives"],
        "positive cases incorrectly classified as negative",
    ),
    definition(
        &["false", "positive"],
        "a negative case incorrectly flagged as positive",
    ),
    definition(
        &["false", "negative"],
        "a positive case incorrectly classified as negative",
    ),
    definition(
        &["network", "intrusion", "detection", "systems"],
        "tools that monitor network traffic for signs of unauthorised activity",
    ),
    definition(
        &["network", "intrusion", "detection", "system"],
        "a tool that monitors network traffic for signs of unauthorised activity",
    ),
    definition(
        &["intrusion", "detection", "systems"],
        "tools that monitor for signs of unauthorised activity in a system or network",
    ),
    definition(
        &["intrusion", "detection", "system"],
        "a tool that monitors for signs of unauthorised activity in a system or network",
    ),
    definition(
        &["cross-validation"],
        "testing a model repeatedly on different portions of data held back from training",
    ),
    definition(
        &["ground", "truth"],
        "the reference labels or measurements used to judge predictions",
    ),
    definition(
        &["record", "access", "telemetry"],
        "logs showing who opened or queried records",
    ),
    definition(
        &["record-access", "telemetry"],
        "logs showing who opened or queried records",
    ),
    definition(
        &["time-to-live"],
        "a limit on how long data stays valid or how far a packet travels",
    ),
    definition(
        &["intrusion", "detection"],
        "monitoring for signs of unauthorised activity in a system or network",
    ),
    definition(
        &["packet", "capture"],
        "a recording of network traffic for analysis",
    ),
    definition(
        &["threat", "model"],
        "a description of possible threats and what an attacker is assumed able to do",
    ),
    definition(
        &["confusion", "matrix"],
        "a table comparing predicted categories with actual categories",
    ),
    definition(
        &["feature", "engineering"],
        "creating or adapting the inputs used by a model",
    ),
    definition(
        &["time-ordered", "split"],
        "a division of records based on when they occurred",
    ),
    definition(
        &["end-to-end", "encryption"],
        "encryption that keeps message content readable solely by the intended endpoints",
    ),
    definition(
        &["multi-factor", "authentication"],
        "checking identity through different kinds of evidence",
    ),
    definition(
        &["differential", "privacy"],
        "a mathematical guarantee that limits how much a result reveals about individual records",
    ),
    definition(
        &["explainable", "artificial", "intelligence"],
        "methods for making a model's decisions understandable",
    ),
    definition(
        &["confidence", "interval"],
        "a range that expresses the uncertainty in an estimate",
    ),
    definition(
        &["interquartile", "range"],
        "the width of the middle half of the values",
    ),
    definition(
        &["randomised", "controlled", "trial"],
        "a study that assigns participants to comparison groups at random",
    ),
    definition(
        &["randomized", "controlled", "trial"],
        "a study that assigns participants to comparison groups at random",
    ),
];

const fn definition(term: &'static [&'static str], gloss: &'static str) -> Definition {
    Definition { term, gloss }
}

struct Occurrence {
    index: usize,
    span: Range<usize>,
    edit_end: usize,
    sentence: usize,
    suffix: Option<&'static str>,
}

fn term_end(text: &str, tokens: &[Word], term: &[&str]) -> Option<usize> {
    let words = tokens.get(..term.len())?;
    if words
        .iter()
        .zip(term)
        .any(|(word, term)| word.normalized != *term)
        || words.windows(2).any(|pair| {
            !text[pair[0].range.end..pair[1].range.start]
                .chars()
                .all(|c| matches!(c, ' ' | '\u{a0}' | '\u{202f}'))
        })
    {
        return None;
    }
    Some(words.last()?.range.end)
}

fn identifier_edge(near: Option<char>, farther: Option<char>) -> bool {
    near.is_some_and(|ch| {
        matches!(ch, '-' | '‐' | '‑' | '_' | '/' | '\\' | '@')
            || ch == '.' && farther.is_some_and(char::is_alphanumeric)
    })
}

fn after_abbreviation(after: &str) -> Option<usize> {
    let trimmed = after.trim_start_matches([' ', '\u{a0}', '\u{202f}']);
    let (inside, _) = trimmed.strip_prefix('(')?.split_once(')')?;
    let capitals = inside.bytes().filter(u8::is_ascii_uppercase).count();
    ((2..=12).contains(&capitals)
        && inside
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'-'))
    .then_some(after.len() - trimmed.len() + inside.len() + 2)
}

fn already_defined(after: &str, gloss: &str) -> bool {
    let glossary_tail = after
        .strip_prefix(", ")
        .is_some_and(|t| t.starts_with(gloss));
    let after = after.trim_start();
    let after =
        if let Some((inner, remainder)) = after.strip_prefix('(').and_then(|t| t.split_once(')')) {
            // A short acronym or a citation alone gives no plain-language meaning.
            if words(inner).len() >= 2
                && !inner.contains(char::is_numeric)
                && !inner
                    .get(..4)
                    .is_some_and(|s| s.eq_ignore_ascii_case("see "))
            {
                return true;
            }
            remainder
        } else {
            after
        };
    if glossary_tail
        || after
            .trim_start()
            .strip_prefix(':')
            .is_some_and(|rest| rest.split_whitespace().count() >= 3)
    {
        return true;
    }
    [
        ", meaning ",
        ", that is, ",
        "means ",
        "refers to ",
        "is defined as ",
        "describes ",
        "is when ",
        "is a change ",
        "is a technique ",
        "is a method ",
        "is the process ",
        "is the practice ",
        "is the ability ",
    ]
    .iter()
    .any(|prefix| {
        after
            .trim_start()
            .get(..prefix.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
    })
}

fn gloss_suffix(after: &str) -> Option<&'static str> {
    // Insert only after a complete noun phrase. A following noun, opening
    // parenthesis, or comma could be a compound, an acronym, or a list.
    if after.starts_with(['.', '?', '!', ';']) {
        return Some("");
    }
    let mut tail = after.split_whitespace();
    let next = tail.next()?;
    if next == "at"
        && tail
            .next()
            .is_some_and(|word| word.trim_end_matches(['.', '?', '!', ',']) == "all")
    {
        return None;
    }
    matches!(
        next,
        "is" | "are"
            | "was"
            | "were"
            | "has"
            | "have"
            | "had"
            | "can"
            | "cannot"
            | "might"
            | "must"
            | "should"
            | "will"
            | "would"
            | "remains"
            | "affects"
            | "distorts"
            | "occurs"
            | "across"
            | "at"
            | "during"
            | "for"
            | "from"
            | "in"
            | "under"
            | "when"
            | "with"
    )
    .then_some(",")
}

fn unresolved_terms(text: &str) -> Vec<Occurrence> {
    let protected = protected_ranges(text);
    let sentences = sentence_ranges(text, &protected);
    let words = words(text);
    let mut occurrences = Vec::new();
    let mut defined = HashSet::new();
    let mut glossed_sentences = HashSet::new();
    let mut next_word = 0;
    for (position, first) in words.iter().enumerate() {
        if position < next_word {
            continue;
        }
        let mut before = text[..first.range.start].chars().rev();
        if identifier_edge(before.next(), before.next()) {
            continue;
        }
        for (index, entry) in GLOSSARY.iter().enumerate() {
            let Some(end) = term_end(text, &words[position..], entry.term) else {
                continue;
            };
            let span = first.range.start..end;
            let mut edge = text[end..].chars();
            if identifier_edge(edge.next(), edge.next()) || overlaps(&protected, &span) {
                continue;
            }
            let explanation_end = end + after_abbreviation(&text[end..]).unwrap_or(0);
            let after = &text[explanation_end..];
            next_word = position + entry.term.len();
            let sentence = sentences.partition_point(|range| range.end <= span.start);
            let prose = sentences.get(sentence).is_some_and(|range| {
                let first_word = words.partition_point(|word| word.range.start < range.start);
                let last_word = words.partition_point(|word| word.range.end <= range.end);
                last_word - first_word >= 4 && text[range.clone()].ends_with(['.', '?', '!'])
            });
            let known = already_defined(after, entry.gloss);
            if known {
                defined.insert(entry.gloss);
                if after
                    .strip_prefix(", ")
                    .is_some_and(|t| t.starts_with(entry.gloss))
                {
                    glossed_sentences.insert(sentence);
                }
                break;
            }
            let listed = text[..span.start].trim_end().ends_with(',')
                || words[..position].last().is_some_and(|previous| {
                    matches!(previous.normalized.as_str(), "and" | "or" | "with")
                });
            occurrences.push(Occurrence {
                index,
                span,
                edit_end: explanation_end,
                sentence,
                suffix: (prose && !listed).then(|| gloss_suffix(after)).flatten(),
            });
            break;
        }
    }
    occurrences.retain(|entry| !defined.contains(GLOSSARY[entry.index].gloss));
    for entry in &mut occurrences {
        if glossed_sentences.contains(&entry.sentence) {
            entry.suffix = None;
        }
    }
    occurrences
}

pub(super) fn explanations(text: &str) -> Vec<(String, &'static str)> {
    let mut seen = HashSet::new();
    unresolved_terms(text)
        .into_iter()
        .filter_map(|entry| {
            let gloss = GLOSSARY[entry.index].gloss;
            seen.insert(gloss)
                .then(|| (text[entry.span].to_owned(), gloss))
        })
        .take(super::MAX_EXCERPTS)
        .collect()
}

pub(super) fn edits(text: &str) -> Vec<(Range<usize>, String)> {
    let mut explained = HashSet::new();
    let mut last_sentence = None;
    unresolved_terms(text)
        .into_iter()
        .filter_map(|entry| {
            let suffix = entry.suffix?;
            let gloss = GLOSSARY[entry.index].gloss;
            if last_sentence == Some(entry.sentence) || !explained.insert(gloss) {
                return None;
            }
            last_sentence = Some(entry.sentence);
            let span = entry.span.start..entry.edit_end;
            let replacement = format!("{}, {gloss}{suffix}", &text[span.clone()]);
            Some((span, replacement))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paraphrase::protected_details_match;

    fn explain(text: &str) -> String {
        let mut result = text.to_owned();
        for (span, replacement) in edits(text).into_iter().rev() {
            result.replace_range(span, &replacement);
        }
        result
    }

    #[test]
    fn defines_a_term_once_and_retains_citations_figures_and_qualifiers() {
        let text = "The audit found no evidence of concept drift in 42 samples (Lee, 2019). Concept drift is examined again later.";
        let revised = "The audit found no evidence of concept drift, a change over time in how inputs relate to the outcome, in 42 samples (Lee, 2019). Concept drift is examined again later.";
        assert_eq!(explain(text), revised);
        assert!(protected_details_match(text, revised));
        assert_eq!(explain(revised), revised);
        assert!(explanations(revised).is_empty());
    }

    #[test]
    fn flags_technical_terms_when_they_cannot_fit_an_in_place_gloss() {
        let text = "The intrusion detection system (IDS) captures class imbalance and concept drift, along with data drift. The queue stores time-to-live fields.";
        assert_eq!(
            explanations(text)
                .iter()
                .map(|(term, _)| term.as_str())
                .collect::<Vec<_>>(),
            [
                "intrusion detection system",
                "class imbalance",
                "concept drift",
                "data drift",
                "time-to-live"
            ]
        );
        assert_eq!(edits(text).len(), 0);
    }

    #[test]
    fn preserves_source_definitions_named_identifiers_and_literals() {
        let text = "Data drift (DD) is a change in model inputs. They labelled “attack surface” in the log at https://example.org/class-imbalance. Use the concept drift_v2 profile and measure data drift in the lab.";
        assert!(explanations(text).is_empty());
        assert_eq!(explain(text), text);
        assert!(explanations("We watched the river drift in the morning.").is_empty());
        assert_eq!(
            explain("The sample exhibits data drift (2025)."),
            "The sample exhibits data drift (2025)."
        );
        assert!(explanations(
            "Data drift: changing inputs over time. We measure data drift again."
        )
        .is_empty());
    }

    #[test]
    fn explains_an_expanded_term_without_breaking_the_abbreviation_pair() {
        let text = "We evaluated an intrusion detection system (IDS).";
        let revised = "We evaluated an intrusion detection system (IDS), a tool that monitors for signs of unauthorised activity in a system or network.";
        assert_eq!(explain(text), revised);
        assert_eq!(explain(revised), revised);
        assert!(protected_details_match(text, revised));
    }

    #[test]
    fn every_definition_preserves_the_common_meaning_guards() {
        for entry in GLOSSARY {
            let text = format!("The team then tested {}.", entry.term.join(" "));
            let result = explain(&text);
            assert_ne!(text, result);
            assert!(protected_details_match(&text, &result), "{result}");
        }
    }
}
