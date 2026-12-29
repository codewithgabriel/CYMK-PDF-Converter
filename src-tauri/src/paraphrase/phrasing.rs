//! Bounded, offline plain-language transformations for short text and phrases.
use super::{capitalize, overlaps, protected_ranges, sentence_ranges, words, Word};
use std::ops::Range;

struct Edit {
    span: Range<usize>,
    replacement: String,
}

// Base, third person present, past / past participle, present participle.
type Forms = [&'static str; 4];
const DO_ANALYSIS: &[Forms] = &[
    ["conduct", "conducts", "conducted", "conducting"],
    ["perform", "performs", "performed", "performing"],
];
const MAKE: &[Forms] = &[["make", "makes", "made", "making"]];
const GIVE: &[Forms] = &[
    ["give", "gives", "gave", "giving"],
    ["provide", "provides", "provided", "providing"],
];

// Match support verbs with unmodified action nouns and the preposition that
// introduces their object. Keep the original object, qualifiers and tense.
const LIGHT_VERBS: &[(&[Forms], &str, Forms)] = &[
    (
        DO_ANALYSIS,
        "an analysis of",
        ["analyze", "analyzes", "analyzed", "analyzing"],
    ),
    (
        DO_ANALYSIS,
        "an assessment of",
        ["assess", "assesses", "assessed", "assessing"],
    ),
    (
        DO_ANALYSIS,
        "an evaluation of",
        ["evaluate", "evaluates", "evaluated", "evaluating"],
    ),
    (
        DO_ANALYSIS,
        "a review of",
        ["review", "reviews", "reviewed", "reviewing"],
    ),
    (
        DO_ANALYSIS,
        "a verification of",
        ["verify", "verifies", "verified", "verifying"],
    ),
    (
        DO_ANALYSIS,
        "a reconciliation of",
        ["reconcile", "reconciles", "reconciled", "reconciling"],
    ),
    (
        DO_ANALYSIS,
        "a comparison of",
        ["compare", "compares", "compared", "comparing"],
    ),
    (
        DO_ANALYSIS,
        "a search for",
        [
            "search for",
            "searches for",
            "searched for",
            "searching for",
        ],
    ),
    (
        DO_ANALYSIS,
        "an audit of",
        ["audit", "audits", "audited", "auditing"],
    ),
    (
        MAKE,
        "a comparison between",
        ["compare", "compares", "compared", "comparing"],
    ),
    (
        MAKE,
        "a calculation of",
        ["calculate", "calculates", "calculated", "calculating"],
    ),
    (
        MAKE,
        "an application for",
        ["apply for", "applies for", "applied for", "applying for"],
    ),
    (
        GIVE,
        "an explanation of",
        ["explain", "explains", "explained", "explaining"],
    ),
    (
        GIVE,
        "a description of",
        ["describe", "describes", "described", "describing"],
    ),
];

const PHRASES: &[(&str, &str)] = &[
    ("in place of", "instead of"),
    ("are different in kind", "differ in kind"),
    (
        "is confined to the first half",
        "is limited to the first half",
    ),
    (
        "is confined to the second half",
        "is limited to the second half",
    ),
    (
        "the individual layers are as follows",
        "here are the individual layers",
    ),
    (
        "the individual steps are as follows",
        "here are the individual steps",
    ),
    (
        "the individual stages are as follows",
        "here are the individual stages",
    ),
    ("capable of detecting", "able to detect"),
    ("withstand deliberate evasion", "resist deliberate evasion"),
    ("over a period of", "over"),
    ("at this stage of the process", "at this stage"),
    ("demonstrate that", "show that"),
    ("demonstrates that", "shows that"),
    ("demonstrated that", "showed that"),
    ("demonstrating that", "showing that"),
    ("in combination with", "together with"),
    ("in conjunction with", "together with"),
    ("in advance of", "before"),
    ("in the same manner as", "in the same way as"),
    (
        "was conducted following the general guidelines",
        "followed the general guidelines",
    ),
    (
        "was conducted following these guidelines",
        "followed these guidelines",
    ),
    ("were found to possess", "were found to have"),
    ("was found to possess", "was found to have"),
    ("is founded on", "is based on"),
    (
        "was founded on the assumption",
        "was based on the assumption",
    ),
    ("constitute a finding", "amount to a finding"),
    ("findings will be disseminated", "findings will be shared"),
    ("disseminates the findings", "shares the findings"),
    ("disseminate the findings", "share the findings"),
    ("dissemination of findings", "sharing the findings"),
    (
        "corroborates this independently",
        "independently supports this",
    ),
    ("each carries a weakness", "each has a weakness"),
    ("of precisely the kind", "of exactly the kind"),
    ("precisely what", "exactly what"),
    ("precisely why", "exactly why"),
    ("precisely so that", "specifically so that"),
    ("in the period from", "from"),
    ("selected on a held-out", "chosen on a held-out"),
    ("on a separate basis", "separately"),
    ("as set out below", "as explained below"),
    ("as set out above", "as explained above"),
    ("is given in section", "appears in section"),
    ("are given in section", "appear in section"),
    ("is stated in section", "appears in section"),
    (
        "been demonstrated independently",
        "been shown independently",
    ),
    ("a legal necessity", "a legal requirement"),
    (
        "was derived from the literature",
        "came from the literature",
    ),
    (
        "were derived from the literature",
        "came from the literature",
    ),
    ("rather than merely", "rather than simply"),
    ("that merely move", "that simply move"),
    (
        "so that it can be compared with",
        "so it can be compared with",
    ),
    ("at the level of detail needed", "in enough detail"),
    ("at the level of detail required", "in enough detail"),
    ("writing up of findings", "writing up the findings"),
    ("at a later date", "later"),
    ("at an earlier date", "earlier"),
    ("subsequent work", "later work"),
    ("subsequent researchers", "later researchers"),
    ("subsequent studies", "later studies"),
    ("subsequent sections", "later sections"),
    ("subsequent analyses", "later analyses"),
    ("subsequent research", "later research"),
    ("subsequent experiments", "later experiments"),
    ("subsequent measurements", "later measurements"),
    ("subsequent tests", "later tests"),
    ("subsequent evaluation", "later evaluation"),
    ("carried out for this work", "conducted for this work"),
    ("carried out for this study", "conducted for this study"),
    (
        "carried out for this research",
        "conducted for this research",
    ),
    ("employ this field", "use this field"),
    ("employing this field", "using this field"),
    ("employ the method", "use the method"),
    ("employing the method", "using the method"),
    ("employ the same method", "use the same method"),
    (
        "permit near-perfect classification",
        "allow near-perfect classification",
    ),
    (
        "permits near-perfect classification",
        "allows near-perfect classification",
    ),
    (
        "permitted near-perfect classification",
        "allowed near-perfect classification",
    ),
    ("implement the screen as", "build the screen as"),
    ("commence", "begin"),
    ("commences", "begins"),
    ("commenced", "began"),
    ("commencing", "beginning"),
    ("thereafter", "after that"),
    ("subsequently", "later"),
];

const QUANTITIES: &[&str] = &[
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "dozen",
    "twenty",
    "thirty",
    "forty",
    "fifty",
    "hundred",
    "thousand",
    "million",
    "billion",
    "trillion",
    "half",
    "two-thirds",
    "three-quarters",
    "one-third",
    "one-quarter",
];

fn joinable(gap: &str) -> bool {
    !gap.is_empty()
        && gap
            .chars()
            .all(|c| matches!(c, ' ' | '\u{00a0}' | '\u{202f}'))
}

fn quantity(text: &str, tokens: &[Word], i: usize, previous: &Word) -> bool {
    let Some(token) = tokens.get(i) else {
        return false;
    };
    let gap = &text[previous.range.end..token.range.start];
    if !joinable(gap) && !matches!(gap, " -" | " −" | " +" | " £" | " $" | " €" | " ₦") {
        return false;
    }
    if matches!(token.normalized.as_str(), "a" | "an") {
        return tokens.get(i + 1).is_some_and(|next| {
            [
                "dozen", "hundred", "thousand", "million", "billion", "trillion", "half",
            ]
            .contains(&next.normalized.as_str())
                && joinable(&text[token.range.end..next.range.start])
        });
    }
    token
        .normalized
        .chars()
        .next()
        .is_some_and(char::is_numeric)
        || QUANTITIES.contains(&token.normalized.as_str())
}

fn match_phrase(text: &str, tokens: &[Word], i: usize, phrase: &str) -> Option<usize> {
    let mut previous = None;
    let mut end = i;
    for term in phrase.split_ascii_whitespace() {
        let token = tokens.get(end)?;
        if token.normalized != term
            || previous.is_some_and(|p| !joinable(&text[p..token.range.start]))
        {
            return None;
        }
        previous = Some(token.range.end);
        end += 1;
    }
    Some(end)
}

fn takes_past_participle(word: &str) -> bool {
    matches!(
        word,
        "have"
            | "has"
            | "had"
            | "having"
            | "am"
            | "is"
            | "are"
            | "was"
            | "were"
            | "be"
            | "been"
            | "being"
            | "haven't"
            | "hasn't"
            | "hadn't"
            | "isn't"
            | "aren't"
            | "wasn't"
            | "weren't"
            | "get"
            | "gets"
            | "got"
            | "gotten"
            | "getting"
    ) || ["'ve", "'s", "'re", "'m"]
        .iter()
        .any(|suffix| word.ends_with(suffix))
}

fn demonstrated_form(
    text: &str,
    tokens: &[Word],
    i: usize,
    sentences: &[Range<usize>],
) -> Option<&'static str> {
    let verb_start = tokens.get(i)?.range.start;
    let sentence = sentences.get(sentences.partition_point(|range| range.end <= verb_start))?;
    let first = tokens.partition_point(|word| word.range.start < sentence.start);
    if first == i {
        return None;
    }
    // A nearby perfect or passive auxiliary selects "shown". Pass over
    // adverbs, but don't guess across punctuation and uncertain words.
    for cursor in (first..i).rev().take(5) {
        let term = &tokens[cursor];
        if !joinable(&text[term.range.end..tokens[cursor + 1].range.start]) {
            break;
        }
        if takes_past_participle(&term.normalized) {
            return Some("shown that");
        }
        let adverb = matches!(
            term.normalized.as_str(),
            "already"
                | "also"
                | "ever"
                | "just"
                | "never"
                | "not"
                | "now"
                | "once"
                | "only"
                | "then"
        ) || (term.normalized.ends_with("ly")
            && !text[term.range.clone()].starts_with(char::is_uppercase));
        if !adverb {
            break;
        }
    }
    // A distant auxiliary can govern either this verb or another clause.
    (!tokens[first..i]
        .iter()
        .any(|term| takes_past_participle(&term.normalized) || term.normalized.ends_with("'d")))
    .then_some("showed that")
}

fn choose(
    text: &str,
    tokens: &[Word],
    i: usize,
    sentences: &[Range<usize>],
) -> Option<(usize, &'static str)> {
    for (support, noun, verbs) in LIGHT_VERBS {
        let Some(form) = support
            .iter()
            .find_map(|forms| forms.iter().position(|f| *f == tokens[i].normalized))
        else {
            continue;
        };
        if let Some(end) = match_phrase(text, tokens, i + 1, noun) {
            if joinable(&text[tokens[i].range.end..tokens[i + 1].range.start])
                && tokens.get(end).is_some_and(|next| {
                    joinable(&text[tokens[end - 1].range.end..next.range.start])
                })
            {
                return Some((end, verbs[form]));
            }
        }
    }
    if let Some(end) = match_phrase(text, tokens, i, "sole reliance on") {
        let start = tokens[i].range.start;
        let lead = i.checked_sub(1).and_then(|index| tokens.get(index));
        let starts_sentence = sentences.iter().any(|sentence| sentence.start == start);
        if starts_sentence
            || lead.is_some_and(|word| {
                word.normalized == "that" && joinable(&text[word.range.end..start])
            })
        {
            return Some((end, "relying solely on"));
        }
    }
    if let Some(end) = match_phrase(text, tokens, i, "will be executed with") {
        if quantity(text, tokens, end, &tokens[end - 1])
            && match_phrase(text, tokens, end + 1, "random seeds").is_some()
            && joinable(&text[tokens[end].range.end..tokens[end + 1].range.start])
        {
            return Some((end, "will be run with"));
        }
    }
    if let Some(lead) = i.checked_sub(1).and_then(|index| tokens.get(index)) {
        if [
            "expected",
            "provided",
            "presented",
            "published",
            "delivered",
        ]
        .contains(&lead.normalized.as_str())
            && joinable(&text[lead.range.end..tokens[i].range.start])
        {
            for (from, to) in [
                ("in the form of a", "as a"),
                ("in the form of an", "as an"),
                ("in the form of the", "as the"),
            ] {
                if let Some(end) = match_phrase(text, tokens, i, from) {
                    return Some((end, to));
                }
            }
        }
    }
    for (from, to) in [
        ("approximately", "roughly"),
        ("on the order of", "on the scale of"),
        ("in the region of", "roughly"),
        ("attain", "reach"),
        ("attains", "reaches"),
        ("attained", "reached"),
        ("attaining", "reaching"),
    ] {
        if let Some(end) = match_phrase(text, tokens, i, from) {
            if quantity(text, tokens, end, &tokens[end - 1]) {
                return Some((end, to));
            }
        }
    }
    for &(from, to) in PHRASES {
        let Some(end) = match_phrase(text, tokens, i, from) else {
            continue;
        };
        // Past/perfect ambiguity: "we have commenced" needs "begun".
        if from == "commenced"
            && i > 0
            && !matches!(
                tokens[i - 1].normalized.as_str(),
                "i" | "we" | "they" | "he" | "she" | "it" | "you"
            )
        {
            continue;
        }
        if from == "demonstrated that" {
            return demonstrated_form(text, tokens, i, sentences)
                .map(|replacement| (end, replacement));
        }
        return Some((end, to));
    }
    None
}

fn short_heading(text: &str) -> Option<Edit> {
    let trimmed = text.trim();
    let (prefix, suffix) = trimmed
        .strip_suffix(':')
        .map_or((trimmed, ""), |rest| (rest, ":"));
    let lower = prefix.to_ascii_lowercase();
    let fixed = [
        ("aim of the study", "Study aim", "Study Aim"),
        ("scope of the study", "Study scope", "Study Scope"),
        (
            "limitations of the study",
            "Study limitations",
            "Study Limitations",
        ),
        (
            "objective of the study",
            "Study objective",
            "Study Objective",
        ),
        (
            "objectives of the study",
            "Study objectives",
            "Study Objectives",
        ),
        (
            "definition of terms",
            "Term definitions",
            "Term Definitions",
        ),
        (
            "dissemination of findings",
            "Sharing the findings",
            "Sharing the Findings",
        ),
        (
            "time plan of the research",
            "Research timeline",
            "Research Timeline",
        ),
        ("timeline of the study", "Study timeline", "Study Timeline"),
    ];
    // Preserve an optional section marker ("B. ") and the source heading's
    // casing, including uppercase academic templates and ordinary title case.
    let (label, head) = prefix
        .split_once(". ")
        .filter(|(label, _)| {
            label.len() <= 3
                && label
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        })
        .map_or(("", prefix), |(label, _)| {
            (&prefix[..label.len() + 2], &prefix[label.len() + 2..])
        });
    if let Some((_, sentence_case, title_case)) = fixed
        .iter()
        .find(|(key, _, _)| head.eq_ignore_ascii_case(key))
    {
        let cased = if head.chars().all(|c| !c.is_alphabetic() || c.is_uppercase()) {
            sentence_case.to_uppercase()
        } else if head
            .split_ascii_whitespace()
            .skip(1)
            .any(|word| word.starts_with(char::is_uppercase))
        {
            (*title_case).to_owned()
        } else if head.starts_with(char::is_uppercase) {
            (*sentence_case).to_owned()
        } else {
            sentence_case.to_lowercase()
        };
        let start = text.len() - text.trim_start().len();
        return Some(Edit {
            span: start..start + trimmed.len(),
            replacement: format!("{label}{cased}{suffix}"),
        });
    }
    let (nominal, subject) = lower.split_once(" of the ")?;
    if !["overview", "limitations", "findings", "results"].contains(&nominal)
        || !["study", "analysis", "experiment", "project", "review"].contains(&subject)
    {
        return None;
    }
    let replacement = if prefix
        .split_ascii_whitespace()
        .last()?
        .starts_with(char::is_uppercase)
    {
        format!("{} {}{suffix}", capitalize(subject), capitalize(nominal))
    } else if prefix.starts_with(char::is_uppercase) {
        format!("{} {nominal}{suffix}", capitalize(subject))
    } else {
        format!("{subject} {nominal}{suffix}")
    };
    let start = text.len() - text.trim_start().len();
    Some(Edit {
        span: start..start + trimmed.len(),
        replacement,
    })
}

fn edits(text: &str, limit: usize) -> Vec<Edit> {
    if limit == 0 || text.trim().is_empty() {
        return vec![];
    }
    if let Some(heading) = short_heading(text) {
        return vec![heading];
    }
    let protected = protected_ranges(text);
    let sentences = sentence_ranges(text, &protected);
    let tokens = words(text);
    let mut found = Vec::new();
    let mut i = 0;
    while i < tokens.len() && found.len() < limit {
        if let Some((end, replacement)) = choose(text, &tokens, i, &sentences) {
            let span = tokens[i].range.start..tokens[end - 1].range.end;
            let source = &text[span.clone()];
            let compound = text[..span.start].ends_with(['-', '‐', '‑', '_', '/', '\\'])
                || text[span.end..].starts_with(['-', '‐', '‑', '_', '/', '\\']);
            if !compound
                && !overlaps(&protected, &span)
                && !source.chars().skip(1).any(char::is_uppercase)
            {
                let replacement = if source.starts_with(char::is_uppercase) {
                    capitalize(replacement)
                } else {
                    replacement.into()
                };
                found.push(Edit { span, replacement });
                i = end;
                continue;
            }
        }
        i += 1;
    }
    found
}

pub(super) fn phrasing_excerpts(text: &str, limit: usize) -> Vec<String> {
    edits(text, limit)
        .into_iter()
        .map(|edit| text[edit.span].to_owned())
        .collect()
}

pub(super) fn rewrite_phrasing(text: &str) -> String {
    let mut revised = String::with_capacity(text.len());
    let mut previous = 0;
    for edit in edits(text, usize::MAX) {
        revised.push_str(&text[previous..edit.span.start]);
        revised.push_str(&edit.replacement);
        previous = edit.span.end;
    }
    revised.push_str(&text[previous..]);
    revised
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn puts_actions_in_verbs_without_dropping_qualifiers_or_modifiers() {
        let old = "We may conduct an analysis of the 15 samples, provided that we perform an evaluation of all models (Ali, 2024).";
        let revised = rewrite_phrasing(old);
        assert_eq!(
            revised,
            "We may analyze the 15 samples, provided that we evaluate all models (Ali, 2024)."
        );
        assert!(super::super::similarity(old, &revised).protected_details_match);
        assert_eq!(
            rewrite_phrasing("We conducted a separate analysis of all models."),
            "We conducted a separate analysis of all models."
        );
        assert_eq!(
            rewrite_phrasing("We are performing a review of the notes."),
            "We are reviewing the notes."
        );
    }

    #[test]
    fn handles_a_short_heading_and_a_single_unambiguous_word() {
        assert_eq!(
            rewrite_phrasing("  Results of the Study: "),
            "  Study Results: "
        );
        assert_eq!(rewrite_phrasing("Thereafter"), "After that");
        assert_eq!(
            rewrite_phrasing(" C. AIM OF THE STUDY: "),
            " C. STUDY AIM: "
        );
        assert_eq!(rewrite_phrasing("Definition of Terms"), "Term Definitions");
        assert_eq!(rewrite_phrasing("Scope of the study"), "Study scope");
        assert_eq!(
            rewrite_phrasing("Principal component analysis"),
            "Principal component analysis"
        );
        assert_eq!(
            rewrite_phrasing("Assistive technology"),
            "Assistive technology"
        );
    }

    #[test]
    fn simplifies_academic_phrases_without_generalizing_ambiguous_uses() {
        assert_eq!(
            rewrite_phrasing("We may conduct a verification of the counts."),
            "We may verify the counts."
        );
        assert_eq!(
            rewrite_phrasing("The method attains 95 per cent accuracy."),
            "The method reaches 95 per cent accuracy."
        );
        assert_eq!(
            rewrite_phrasing("The test will be executed with three random seeds."),
            "The test will be run with three random seeds."
        );
        let ambiguous = "The agreement will be executed with two witnesses.";
        assert_eq!(rewrite_phrasing(ambiguous), ambiguous);
        let already_simple = "The risk of sole reliance on one measure is clear.";
        assert_eq!(rewrite_phrasing(already_simple), already_simple);
        assert_eq!(
            rewrite_phrasing("Support is provided in the form of a grant."),
            "Support is provided as a grant."
        );
        let noun_modifier = "The material in the form of a powder was unstable.";
        assert_eq!(rewrite_phrasing(noun_modifier), noun_modifier);
    }

    #[test]
    fn keeps_exact_quantities_and_respects_context() {
        assert_eq!(
            rewrite_phrasing("Approximately 99.7 per cent; on the order of one billion rows."),
            "Roughly 99.7 per cent; on the scale of one billion rows."
        );
        assert_eq!(
            rewrite_phrasing("The entry is on the order of its appearance."),
            "The entry is on the order of its appearance."
        );
        assert_eq!(
            rewrite_phrasing("They have commenced tests."),
            "They have commenced tests."
        );
        assert_eq!(
            rewrite_phrasing("They commenced tests."),
            "They began tests."
        );
        assert_eq!(
            rewrite_phrasing("They have demonstrated that the value is unchanged."),
            "They have shown that the value is unchanged."
        );
    }

    #[test]
    fn protects_quotations_links_and_compounds() {
        let source = "The trials indicate that “we conduct an analysis of data” (subsequent work). See https://example.org/thereafter and Commence-Test.";
        assert_eq!(rewrite_phrasing(source), source);
        assert_eq!(
            phrasing_excerpts("We demonstrate that the estimate is approximately 10.", 1),
            ["demonstrate that"]
        );
    }

    #[test]
    fn distinguishes_simple_past_and_perfect_or_passive_verb_forms() {
        for (before, after) in [
            (
                "The trial demonstrated that the estimate agreed.",
                "The trial showed that the estimate agreed.",
            ),
            (
                "Trials have repeatedly demonstrated that the estimate agreed.",
                "Trials have repeatedly shown that the estimate agreed.",
            ),
            (
                "It has been conclusively demonstrated that the estimate agreed.",
                "It has been conclusively shown that the estimate agreed.",
            ),
            (
                "It wasn't demonstrated that the estimate agreed.",
                "It wasn't shown that the estimate agreed.",
            ),
        ] {
            assert_eq!(rewrite_phrasing(before), after);
        }
        let ambiguous =
            "The authors had, despite early doubts, demonstrated that the estimate agreed.";
        assert_eq!(rewrite_phrasing(ambiguous), ambiguous);
    }
}
