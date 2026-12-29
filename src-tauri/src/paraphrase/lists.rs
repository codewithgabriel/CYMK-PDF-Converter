//! Plain-language treatment of explicitly enumerated lists and research actions.
use super::{boundaries, protected_ranges, words};

const CARDINALS: &[&str] = &[
    "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
];
const LIST_NOUNS: &[&str] = &[
    "approaches",
    "areas",
    "categories",
    "checks",
    "classes",
    "components",
    "defects",
    "directions",
    "factors",
    "findings",
    "groups",
    "layers",
    "methods",
    "metrics",
    "objectives",
    "parts",
    "phases",
    "properties",
    "purposes",
    "quantities",
    "questions",
    "reasons",
    "signals",
    "sources",
    "steps",
    "tasks",
    "types",
    "weaknesses",
];

pub(super) fn revise_sentence(sentence: &str) -> Option<String> {
    let body = sentence.strip_suffix('.')?;
    let protected = protected_ranges(body);
    let colons = boundaries(body, ": ", &protected);
    let [colon] = colons.as_slice() else {
        return None;
    };
    let head = &body[..*colon];
    let items = &body[*colon + 2..];
    let head_words = words(head);
    let count = head_words
        .iter()
        .rposition(|w| CARDINALS.contains(&w.normalized.as_str()))?;
    let tail = &head_words[count + 1..];
    if tail.is_empty() || tail.len() > 4 || !LIST_NOUNS.contains(&tail.last()?.normalized.as_str())
    {
        return None;
    }
    // Require an explicit list rather than a following explanation or quote.
    if words(items).len() < 10
        || !boundaries(items, "; ", &protected_ranges(items)).is_empty()
        || items.starts_with(['"', '\'', '“', '‘', '('])
        || !items.contains(", and ") && !items.contains("; and ") && !items.contains(" and ")
        || head.contains(['?', ';', ':'])
    {
        return None;
    }
    // Headings and commands are not declarative introductions (e.g. "Use
    // three steps"). Preserve imperatives, negatives and conditional scope.
    let first = head_words.first()?.normalized.as_str();
    if !matches!(
        first,
        "a" | "an" | "the" | "this" | "that" | "these" | "it" | "we" | "they" | "there"
    ) || !head_words[..count].iter().any(|w| {
        matches!(
            w.normalized.as_str(),
            "address"
                | "addresses"
                | "comprise"
                | "comprises"
                | "cover"
                | "covers"
                | "has"
                | "have"
                | "identifies"
                | "identified"
                | "includes"
                | "include"
                | "included"
                | "lists"
                | "measures"
                | "measured"
                | "use"
                | "uses"
                | "used"
                | "will"
                | "collects"
                | "compares"
                | "monitors"
                | "is"
                | "are"
        )
    }) || head_words.iter().any(|w| {
        matches!(
            w.normalized.as_str(),
            "if" | "unless"
                | "not"
                | "never"
                | "no"
                | "whether"
                | "although"
                | "however"
                | "except"
                | "only"
        )
    }) {
        return None;
    }
    // List items stay in their original order and wording. The period
    // separates the framing statement from the inventory.
    Some(format!("{head}. These are {items}."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separates_a_numbered_list_without_changing_its_items() {
        let original = "The study uses three public sources: the national survey, the archive with verified labels, and a regional register.";
        assert_eq!(revise_sentence(original).as_deref(), Some("The study uses three public sources. These are the national survey, the archive with verified labels, and a regional register."));
        assert!(revise_sentence("The study does not use three public sources: the national survey, the archive with verified labels, and a regional register.").is_none());
        assert!(revise_sentence("Use three public sources: the national survey, the archive with verified labels, and a regional register.").is_none());
    }
}
