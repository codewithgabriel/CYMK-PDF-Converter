//! Local definitions take precedence over the glossary. Preserve the short
//! form at first use so later uses, references and technical names still work.
use super::{
    capitalize, expanded_tokens, literals, meaning_markers, overlaps, protected_ranges,
    sentence_ranges, words, Word,
};
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

const CORE: &[(&str, &str)] = &[
    ("API", "application programming interface"),
    ("AUC-PR", "area under the precision–recall curve"),
    ("CMYK", "cyan, magenta, yellow and black"),
    ("CPU", "central processing unit"),
    ("DOCX", "Office Open Extensible Markup Language document"),
    ("GPU", "graphics processing unit"),
    ("HTML", "Hypertext Markup Language"),
    ("HTTP", "Hypertext Transfer Protocol"),
    ("HTTPS", "Hypertext Transfer Protocol Secure"),
    ("JSON", "JavaScript Object Notation"),
    ("LANL", "Los Alamos National Laboratory"),
    ("PDF", "Portable Document Format"),
    ("RAM", "random-access memory"),
    ("SQL", "Structured Query Language"),
    ("TCP", "Transmission Control Protocol"),
    ("UDP", "User Datagram Protocol"),
    ("URL", "uniform resource locator"),
    ("USB", "Universal Serial Bus"),
    ("XML", "Extensible Markup Language"),
];

const CONTEXTUAL: &[(&str, &str, &[&str])] = &[
    (
        "AI",
        "artificial intelligence",
        &[
            "machine learning",
            "neural",
            "algorithm",
            "chatbot",
            "language model",
            "generative",
        ],
    ),
    (
        "AUC",
        "area under the curve",
        &["classification", "classifier", "roc", "precision", "recall"],
    ),
    (
        "DNS",
        "Domain Name System",
        &["domain", "network", "resolution", "resolver"],
    ),
    (
        "IDS",
        "intrusion detection system",
        &[
            "intrusion",
            "attack",
            "network",
            "detector",
            "cybersecurity",
        ],
    ),
    (
        "LIME",
        "Local Interpretable Model-Agnostic Explanations",
        &[
            "explainer",
            "explanation",
            "interpretability",
            "interpretation",
        ],
    ),
    (
        "NIDS",
        "network intrusion detection system",
        &[
            "intrusion",
            "attack",
            "network",
            "detector",
            "cybersecurity",
        ],
    ),
    (
        "OCR",
        "optical character recognition",
        &["image", "scan", "extract", "recognition"],
    ),
    (
        "PCA",
        "principal component analysis",
        &["component", "dimensionality", "feature", "variance"],
    ),
    (
        "ROC",
        "receiver operating characteristic",
        &[
            "curve",
            "auc",
            "classification",
            "classifier",
            "true positive",
            "false positive",
        ],
    ),
    (
        "SHAP",
        "Shapley additive explanations",
        &["explain", "attribution", "model", "shapley"],
    ),
    (
        "SMOTE",
        "Synthetic Minority Over-sampling Technique",
        &["sampling", "imbalance", "minority", "class"],
    ),
];

const UPPERCASE_WORDS: &[&str] = &["AND", "ARE", "FOR", "NOT", "THE", "WITH"];

#[derive(Default)]
pub(crate) struct Glossary {
    // None records conflicting or unsuitable definitions, blocking fallback.
    learned: BTreeMap<String, Option<String>>,
}

impl Glossary {
    pub(crate) fn from_document<'a>(paragraphs: impl IntoIterator<Item = &'a str>) -> Self {
        let mut glossary = Self::default();
        for paragraph in paragraphs {
            if !paragraph.contains('(') {
                continue;
            }
            let protected = protected_ranges(paragraph);
            let tokens = words(paragraph);
            for (short, full) in definitions(paragraph, &tokens, &protected) {
                let candidate = (is_safe_definition(full)).then(|| {
                    if curated_definition(short)
                        .is_some_and(|known| known.eq_ignore_ascii_case(full))
                    {
                        curated_definition(short).unwrap().to_owned()
                    } else if starts_sentence(paragraph, full, &protected) {
                        lowercase_sentence_head(full)
                    } else {
                        full.to_owned()
                    }
                });
                let known = glossary
                    .learned
                    .entry(short.to_owned())
                    .or_insert_with(|| candidate.clone());
                if known.as_deref().map(str::to_lowercase)
                    != candidate.as_deref().map(str::to_lowercase)
                {
                    *known = None;
                }
            }
        }
        glossary
    }

    pub(crate) fn edits(&self, text: &str) -> Vec<(Range<usize>, String)> {
        self.suggestions(text)
            .into_iter()
            .map(|suggestion| (suggestion.span, suggestion.replacement))
            .collect()
    }

    pub(crate) fn excerpts(&self, text: &str, limit: usize) -> Vec<String> {
        self.suggestions(text)
            .into_iter()
            .take(limit)
            .map(|suggestion| suggestion.acronym.to_owned())
            .collect()
    }

    pub(crate) fn unresolved_excerpts(&self, text: &str, limit: usize) -> Vec<String> {
        if is_heading_case(text) {
            return Vec::new();
        }
        let protected = protected_ranges(text);
        let tokens = words(text);
        let explicit = definitions(text, &tokens, &protected);
        let lowercase = text.to_lowercase();
        let mut seen = BTreeSet::new();
        tokens
            .iter()
            .filter(|word| !within_definition(text, word, &explicit))
            .filter_map(|word| eligible_acronym(text, word, &protected))
            .filter(|acronym| {
                let base = split_acronym(acronym).unwrap();
                !explicit.iter().any(|(defined, _)| *defined == base)
                    && self.lookup(acronym, &lowercase).is_none()
                    && (self.learned.contains_key(base) || likely_abbreviation(acronym))
                    && seen.insert(base)
            })
            .take(limit)
            .map(str::to_owned)
            .collect()
    }

    pub(crate) fn literals_match(&self, original: &str, revised: &str) -> bool {
        let mut missing = literals(original);
        let revised_protected = protected_ranges(revised);
        let mut new_literals = Vec::new();
        for range in &revised_protected {
            let literal = &revised[range.clone()];
            if let Some(count) = missing.get_mut(literal).filter(|count| **count != 0) {
                *count -= 1;
            } else {
                new_literals.push((literal, range.start));
            }
        }
        if missing.values().any(|count| *count != 0) {
            return false;
        }
        if new_literals.is_empty() {
            return true;
        }
        let original_protected = protected_ranges(original);
        let lower = original.to_lowercase();
        let mut annotations = BTreeSet::new();
        new_literals.into_iter().all(|(literal, at)| {
            let Some(acronym) = annotation(literal) else {
                return false;
            };
            let Some(full) = self.lookup(acronym, &lower) else {
                return false;
            };
            annotations.insert(split_acronym(acronym).unwrap())
                && preceding_definition(revised, at, &full, &revised_protected).is_some()
                && free_use_count(original, acronym, &original_protected)
                    == free_use_count(revised, acronym, &revised_protected) + 1
        })
    }

    fn lookup(&self, short: &str, lowercase: &str) -> Option<Cow<'_, str>> {
        let base = split_acronym(short)?;
        let full = if let Some(learned) = self.learned.get(base) {
            learned.as_deref()?
        } else {
            CORE.iter()
                .find_map(|&(acronym, full)| (acronym == base).then_some(full))
                .or_else(|| {
                    CONTEXTUAL.iter().find_map(|&(acronym, full, terms)| {
                        (acronym == base && terms.iter().any(|term| lowercase.contains(term)))
                            .then_some(full)
                    })
                })?
        };
        if short == base {
            Some(Cow::Borrowed(full))
        } else {
            regular_plural(full).map(Cow::Owned)
        }
    }

    fn suggestions<'a>(&self, text: &'a str) -> Vec<Suggestion<'a>> {
        if is_heading_case(text) {
            return Vec::new();
        }
        let protected = protected_ranges(text);
        let sentences = sentence_ranges(text, &protected);
        let tokens = words(text);
        let explicit = definitions(text, &tokens, &protected);
        let mut used: BTreeSet<_> = explicit.iter().map(|(acronym, _)| *acronym).collect();
        let lowercase = text.to_lowercase();
        let mut suggestions = Vec::new();
        for (index, word) in tokens.iter().enumerate() {
            let Some(acronym) = eligible_acronym(text, word, &protected) else {
                continue;
            };
            if within_definition(text, word, &explicit) {
                continue;
            }
            let Some(full) = self.lookup(acronym, &lowercase) else {
                continue;
            };
            if !used.insert(split_acronym(acronym).unwrap()) {
                continue;
            }
            let at_sentence_start = sentences
                .binary_search_by_key(&word.range.start, |sentence| sentence.start)
                .is_ok();
            let mut span = word.range.clone();
            let mut replacement = if at_sentence_start {
                capitalize(&full)
            } else {
                full.to_string()
            };
            let previous = index.checked_sub(1).map(|i| &tokens[i]);
            if let Some(article) = previous.filter(|article| {
                matches!(article.normalized.as_str(), "a" | "an")
                    && text[article.range.end..span.start]
                        .chars()
                        .all(char::is_whitespace)
            }) {
                let expected = indefinite_article(&full);
                if article.normalized != expected {
                    let raw = &text[article.range.clone()];
                    let fixed = if raw.starts_with(char::is_uppercase) {
                        capitalize(expected)
                    } else {
                        expected.to_owned()
                    };
                    replacement = format!(
                        "{fixed}{}{replacement}",
                        &text[article.range.end..span.start]
                    );
                    span.start = article.range.start;
                }
            }
            replacement.push_str(&format!(" ({acronym})"));
            suggestions.push(Suggestion {
                span,
                replacement,
                acronym,
            });
        }
        suggestions
    }
}

struct Suggestion<'a> {
    span: Range<usize>,
    replacement: String,
    acronym: &'a str,
}

fn split_acronym(short: &str) -> Option<&str> {
    let base = short.strip_suffix('s').unwrap_or(short);
    ((2..=12).contains(&base.len())
        && base
            .split('-')
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_uppercase())))
    .then_some(base)
}

fn regular_plural(full: &str) -> Option<String> {
    const NOUNS: &[&str] = &[
        "device",
        "example",
        "file",
        "format",
        "guide",
        "interface",
        "layer",
        "model",
        "network",
        "point",
        "protocol",
        "record",
        "service",
        "standard",
        "system",
        "tool",
        "unit",
    ];
    let noun = full.split_whitespace().last()?.to_ascii_lowercase();
    NOUNS.contains(&noun.as_str()).then(|| format!("{full}s"))
}

fn annotation(literal: &str) -> Option<&str> {
    let short = literal.strip_prefix('(')?.strip_suffix(')')?.trim();
    split_acronym(short).map(|_| short)
}

fn standalone(text: &str, range: &Range<usize>) -> bool {
    let before = &text[..range.start];
    let after = &text[range.end..];
    let attached = |ch: char| matches!(ch, '_' | '/' | '\\' | '@' | '#' | '-' | '‐' | '‑');
    !before.chars().next_back().is_some_and(attached)
        && !after.chars().next().is_some_and(attached)
        && !before
            .strip_suffix('.')
            .is_some_and(|value| value.ends_with(char::is_alphanumeric))
        && !after
            .strip_prefix('.')
            .is_some_and(|value| value.starts_with(char::is_alphanumeric))
}

fn eligible_acronym<'a>(
    text: &'a str,
    token: &Word,
    protected: &[Range<usize>],
) -> Option<&'a str> {
    let short = &text[token.range.clone()];
    (split_acronym(short).is_some()
        && standalone(text, &token.range)
        && !overlaps(protected, &token.range))
    .then_some(short)
}

fn free_use_count(text: &str, acronym: &str, protected: &[Range<usize>]) -> usize {
    let tokens = words(text);
    let explicit = definitions(text, &tokens, protected);
    tokens
        .iter()
        .filter(|word| {
            eligible_acronym(text, word, protected) == Some(acronym)
                && !within_definition(text, word, &explicit)
        })
        .count()
}

fn within_definition(text: &str, word: &Word, definitions: &[(&str, &str)]) -> bool {
    definitions.iter().any(|(_, full)| {
        let start = full.as_ptr() as usize - text.as_ptr() as usize;
        start <= word.range.start && word.range.end <= start + full.len()
    })
}

fn starts_sentence(text: &str, full: &str, protected: &[Range<usize>]) -> bool {
    let start = full.as_ptr() as usize - text.as_ptr() as usize;
    sentence_ranges(text, protected)
        .binary_search_by_key(&start, |sentence| sentence.start)
        .is_ok()
}

fn lowercase_sentence_head(text: &str) -> String {
    // Keep title-case and proper names. A single initial capital on an
    // otherwise lowercase definition is normally sentence capitalization.
    let mut characters = text.chars();
    let Some(first) = characters.next() else {
        return String::new();
    };
    if characters.as_str().chars().any(char::is_uppercase) {
        return text.to_owned();
    }
    first.to_lowercase().chain(characters).collect()
}

fn definitions<'a>(
    text: &'a str,
    tokens: &[Word],
    protected: &[Range<usize>],
) -> Vec<(&'a str, &'a str)> {
    let mut found = Vec::new();
    for range in protected {
        let Some(inner) = text[range.clone()]
            .strip_prefix('(')
            .and_then(|value| value.strip_suffix(')'))
        else {
            continue;
        };
        let count = tokens.partition_point(|word| word.range.end <= range.start);
        let lead = &tokens[..count];
        let Some(last) = lead.last() else {
            continue;
        };
        if !text[last.range.end..range.start]
            .chars()
            .all(char::is_whitespace)
        {
            continue;
        }
        let inner = inner.trim();
        if let Some(base) = split_acronym(inner) {
            if let Some(full) = curated_definition(base).and_then(|full| {
                let plural;
                let full = if base == inner {
                    full
                } else {
                    plural = regular_plural(full)?;
                    &plural
                };
                preceding_definition(text, range.start, full, protected)
            }) {
                let full = if base == inner {
                    full
                } else {
                    &full[..full.len() - 1]
                };
                found.push((base, full));
                continue;
            }
            for word in lead.iter().rev().take(base.len() * 2).skip(1) {
                let span = word.range.start..last.range.end;
                let full = &text[span.clone()];
                if initials_match(full, base) && !overlaps(protected, &span) {
                    // A learned plural ending may be ambiguous. Recognize
                    // known regular endings and otherwise leave it unresolved.
                    let full = if base == inner {
                        full
                    } else {
                        let Some(singular) = full
                            .strip_suffix('s')
                            .filter(|form| regular_plural(form).is_some())
                        else {
                            break;
                        };
                        singular
                    };
                    found.push((base, full));
                    break;
                }
            }
        } else if let Some(short) = eligible_acronym(text, last, protected) {
            let base = split_acronym(short).unwrap();
            let full = if short == base {
                Some(inner)
            } else {
                inner
                    .strip_suffix('s')
                    .filter(|form| regular_plural(form).is_some())
            };
            if let Some(full) = full.filter(|full| {
                initials_match(full, base)
                    || curated_definition(base)
                        .is_some_and(|known| known.eq_ignore_ascii_case(full))
            }) {
                found.push((base, full));
            }
        }
    }
    found
}

fn curated_definition(short: &str) -> Option<&'static str> {
    CORE.iter()
        .find_map(|&(acronym, full)| (acronym == short).then_some(full))
        .or_else(|| {
            CONTEXTUAL
                .iter()
                .find_map(|&(acronym, full, _)| (acronym == short).then_some(full))
        })
}

fn preceding_definition<'a>(
    text: &'a str,
    at: usize,
    full: &str,
    protected: &[Range<usize>],
) -> Option<&'a str> {
    let lead = text[..at].trim_end();
    let start = lead.len().checked_sub(full.len())?;
    let actual = lead.get(start..)?;
    if actual.to_lowercase() != full.to_lowercase()
        || lead[..start]
            .chars()
            .next_back()
            .is_some_and(|ch| ch.is_alphanumeric() || ch == '-')
        || overlaps(protected, &(start..lead.len()))
    {
        return None;
    }
    Some(actual)
}

fn initials_match(full: &str, short: &str) -> bool {
    const CONNECTORS: &[&str] = &["and", "for", "in", "of", "on", "the", "to"];
    if full
        .chars()
        .any(|ch| !ch.is_alphabetic() && !matches!(ch, ' ' | '\u{00a0}' | '-' | '‐' | '‑' | '–'))
    {
        return false;
    }
    let pieces: Vec<_> = full
        .split(|ch: char| ch.is_whitespace() || matches!(ch, '-' | '‐' | '‑' | '–'))
        .filter(|piece| !piece.is_empty())
        .collect();
    if pieces.len() < 2 || pieces[0].len() < 2 || pieces[pieces.len() - 1].len() < 2 {
        return false;
    }
    let key: String = short.chars().filter(|ch| *ch != '-').collect();
    [false, true].into_iter().any(|omit_connectors| {
        let mut initials = pieces
            .iter()
            .filter(|piece| {
                !omit_connectors || !CONNECTORS.contains(&piece.to_ascii_lowercase().as_str())
            })
            .filter_map(|piece| piece.chars().next());
        let matches = key.chars().all(|letter| {
            initials
                .next()
                .is_some_and(|initial| initial.eq_ignore_ascii_case(&letter))
        });
        matches && initials.next().is_none()
    })
}

fn is_safe_definition(full: &str) -> bool {
    full.len() <= 128 && meaning_markers(&expanded_tokens(full)).is_empty()
}

fn is_heading_case(text: &str) -> bool {
    !text.chars().any(char::is_lowercase)
}

fn likely_abbreviation(short: &str) -> bool {
    (3..=6).contains(&short.len())
        && !UPPERCASE_WORDS.contains(&short)
        && !short.starts_with("HTTP")
}

fn indefinite_article(full: &str) -> &'static str {
    let lower = full.to_ascii_lowercase();
    let first = lower.split_whitespace().next().unwrap_or_default();
    if ["honest", "honor", "hour", "heir"]
        .iter()
        .any(|prefix| first.starts_with(prefix))
    {
        "an"
    } else if ["euro", "one", "uni", "use", "usu", "uti"]
        .iter()
        .any(|prefix| first.starts_with(prefix))
    {
        "a"
    } else if first.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "an"
    } else {
        "a"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expand(glossary: &Glossary, text: &str) -> String {
        let mut result = text.to_owned();
        for (range, replacement) in glossary.edits(text).into_iter().rev() {
            result.replace_range(range, &replacement);
        }
        result
    }

    #[test]
    fn learns_explicit_definitions_and_expands_once_per_paragraph() {
        let glossary = Glossary::from_document([
            "The archived practice guide (APG) is available.",
            "NSS (network security standard) is defined here.",
            "Law Enforcement Information System (LEIS): A technical term.",
        ]);
        let source = "APG covers LEIS. The APG also covers NSS.";
        let revised = "Archived practice guide (APG) covers Law Enforcement Information System (LEIS). The APG also covers network security standard (NSS).";
        assert_eq!(expand(&glossary, source), revised);
        assert!(glossary.literals_match(source, revised));
        assert_eq!(expand(&glossary, revised), revised);
        assert_eq!(glossary.excerpts(source, 2), ["APG", "LEIS"]);
    }

    #[test]
    fn does_not_guess_conflicts_or_change_already_defined_terms() {
        let glossary = Glossary::from_document([
            "Intrusion detection system (IDS) is defined here.",
            "Integrated data store (IDS) is also used.",
            "The archived practice guide (APG) is available.",
        ]);
        let source = "The IDS uses the archived practice guide (APG). This APG has 42 sections.";
        assert_eq!(expand(&glossary, source), source);
        assert_eq!(glossary.unresolved_excerpts(source, 4), ["IDS"]);
    }

    #[test]
    fn fixes_the_article_and_protects_references_identifiers_and_literals() {
        let source = "An SQL query selected API, API_KEY, NF-UNSW-NB15-v3, API.md, “API” and https://site.test/API (Ng, 2024).";
        let glossary = Glossary::default();
        let revised = "A Structured Query Language (SQL) query selected application programming interface (API), API_KEY, NF-UNSW-NB15-v3, API.md, “API” and https://site.test/API (Ng, 2024).";
        assert_eq!(expand(&glossary, source), revised);
        assert!(glossary.literals_match(source, revised));
        assert!(!glossary.literals_match(source, &revised.replace("Ng, 2024", "Lee, 2024")));
        assert!(!glossary.literals_match(
            source,
            &revised.replace("Structured Query Language", "Special Query List")
        ));
        assert!(
            !glossary.literals_match(source, &revised.replace(" (SQL) query", " (SQL) SQL query"))
        );
    }

    #[test]
    fn observations_and_names_require_context_before_expanding() {
        let glossary = Glossary::default();
        assert_eq!(
            expand(&glossary, "We compared AI and IDS."),
            "We compared AI and IDS."
        );
        assert_eq!(
            expand(&glossary, "The machine learning detector evaluated IDS and AI."),
            "The machine learning detector evaluated intrusion detection system (IDS) and artificial intelligence (AI)."
        );
        assert_eq!(
            expand(&glossary, "LIST OF API SETTINGS"),
            "LIST OF API SETTINGS"
        );
        assert_eq!(
            expand(&glossary, "We report AUC-PR."),
            "We report area under the precision–recall curve (AUC-PR)."
        );
    }

    #[test]
    fn handles_regular_plurals_and_does_not_reexpand_curated_forms() {
        let glossary =
            Glossary::from_document(["Intrusion detection systems (IDSs) are evaluated here."]);
        let source = "IDSs emit logs. One IDS ran on the test network. The DOCX has a second DOCX attachment. The AUC-PR was lower than the first AUC-PR.";
        let revised = "Intrusion detection systems (IDSs) emit logs. One IDS ran on the test network. The Office Open Extensible Markup Language document (DOCX) has a second DOCX attachment. The area under the precision–recall curve (AUC-PR) was lower than the first AUC-PR.";
        assert_eq!(expand(&glossary, source), revised);
        assert!(glossary.literals_match(source, revised));
        assert_eq!(expand(&glossary, revised), revised);
        assert_eq!(
            expand(&Glossary::from_document([revised]), revised),
            revised
        );
        assert_eq!(
            expand(&glossary, "The IDS began yesterday."),
            "The intrusion detection system (IDS) began yesterday."
        );
    }
}
