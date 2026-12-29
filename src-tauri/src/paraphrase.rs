//! Conservative, offline style analysis for English prose. Patterns describe
//! the writing on the page; they do not determine authorship or meaning.

use serde::Serialize;
use std::collections::BTreeMap;
use std::ops::Range;

mod abbreviations;
mod claim_restructure;
mod clause_variation;
mod contributions;
mod coverage;
mod finding_restructure;
mod full_review;
mod jargon;
mod lists;
mod literature_claims;
mod measurement;
mod parser;
mod phrasing;
mod quantities;
mod restructure;
mod syntax;

pub(crate) use abbreviations::Glossary;

const MAX_PARAGRAPH_BYTES: usize = 128 * 1024;
const MAX_EXCERPTS: usize = 6;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleFinding {
    pub code: &'static str,
    pub label: &'static str,
    pub message: &'static str,
    pub excerpts: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Similarity {
    pub score: u8,
    pub protected_details_match: bool,
    pub notes: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SuggestionKind {
    Copyedit,
    Structural,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    DraftWrapper,
    Framing,
    Connector,
    Wordiness,
    VagueFraming,
}

struct Rule {
    from: &'static str,
    to: Option<&'static str>,
    kind: Kind,
    opening_only: bool,
}

// Keep these substitutions explicit and grammatical in their supported form.
// Terms with several senses (such as "landscape" or "tapestry") are not
// rewritten or flagged by themselves.
const RULES: &[Rule] = &[
    rule("as an ai language model", None, Kind::DraftWrapper, true),
    rule("as an ai assistant", None, Kind::DraftWrapper, true),
    rule("here is a revised version", None, Kind::DraftWrapper, true),
    rule(
        "here is the revised version",
        None,
        Kind::DraftWrapper,
        true,
    ),
    rule("here's a revised version", None, Kind::DraftWrapper, true),
    rule("here's the revised version", None, Kind::DraftWrapper, true),
    rule(
        "here is the requested rewrite",
        None,
        Kind::DraftWrapper,
        true,
    ),
    rule(
        "here's the requested rewrite",
        None,
        Kind::DraftWrapper,
        true,
    ),
    rule("it is important to note that", None, Kind::Framing, true),
    rule("it is imperative to note that", None, Kind::Framing, true),
    rule("it should be noted that", None, Kind::Framing, true),
    rule("it is worth noting that", Some(""), Kind::Framing, true),
    rule(
        "it is interesting to note that",
        Some(""),
        Kind::Framing,
        true,
    ),
    rule(
        "it is essential to understand that",
        None,
        Kind::Framing,
        true,
    ),
    rule(
        "it is necessary to recognize that",
        None,
        Kind::Framing,
        true,
    ),
    rule("it is no secret that", None, Kind::Framing, true),
    rule("it goes without saying that", None, Kind::Framing, true),
    rule(
        "it is widely acknowledged that",
        None,
        Kind::VagueFraming,
        true,
    ),
    rule("as we all know", None, Kind::VagueFraming, true),
    rule(
        "in today's fast-paced world",
        None,
        Kind::VagueFraming,
        true,
    ),
    rule(
        "in the ever-evolving landscape",
        None,
        Kind::VagueFraming,
        true,
    ),
    rule("furthermore", Some("also"), Kind::Connector, true),
    rule("moreover", Some("what’s more"), Kind::Connector, true),
    rule("in addition to this", Some("also"), Kind::Connector, true),
    rule("in conclusion", Some("to sum up"), Kind::Connector, true),
    rule(
        "to put it another way",
        Some("in other words"),
        Kind::Connector,
        true,
    ),
    rule("having said that", Some("that said"), Kind::Connector, true),
    rule(
        "with that being said",
        Some("that said"),
        Kind::Connector,
        true,
    ),
    rule("in order to", Some("to"), Kind::Wordiness, false),
    rule(
        "due to the fact that",
        Some("because"),
        Kind::Wordiness,
        false,
    ),
    rule(
        "on account of the fact that",
        Some("because"),
        Kind::Wordiness,
        false,
    ),
    rule("in the event that", Some("if"), Kind::Wordiness, false),
    rule("at this point in time", None, Kind::Wordiness, false),
    rule("at the present time", Some("now"), Kind::Wordiness, false),
    rule(
        "in spite of the fact that",
        Some("although"),
        Kind::Wordiness,
        false,
    ),
    rule("regardless of the fact that", None, Kind::Wordiness, false),
    rule("with regard to", Some("about"), Kind::Wordiness, false),
    rule(
        "a sufficient number of",
        Some("enough"),
        Kind::Wordiness,
        false,
    ),
    rule(
        "during the course of",
        Some("during"),
        Kind::Wordiness,
        false,
    ),
    rule(
        "in close proximity to",
        Some("near"),
        Kind::Wordiness,
        false,
    ),
    rule("prior to", Some("before"), Kind::Wordiness, false),
    rule(
        "with the exception of",
        Some("except"),
        Kind::Wordiness,
        false,
    ),
    rule(
        "on a daily basis",
        Some("every day"),
        Kind::Wordiness,
        false,
    ),
    rule(
        "is of the utmost importance",
        Some("is extremely important"),
        Kind::Wordiness,
        false,
    ),
    rule(
        "plays a pivotal role in",
        Some("plays a key role in"),
        Kind::Wordiness,
        false,
    ),
    rule("pivotal for", Some("key to"), Kind::Wordiness, false),
    rule("delve into", None, Kind::Wordiness, false),
    rule(
        "take into consideration",
        Some("consider"),
        Kind::Wordiness,
        false,
    ),
    rule("over the course of", Some("over"), Kind::Wordiness, false),
    rule(
        "for the duration of",
        Some("throughout"),
        Kind::Wordiness,
        false,
    ),
    rule("make use of", Some("use"), Kind::Wordiness, false),
    rule("made use of", Some("used"), Kind::Wordiness, false),
    rule("makes use of", Some("uses"), Kind::Wordiness, false),
    rule(
        "through the use of",
        Some("by using"),
        Kind::Wordiness,
        false,
    ),
    rule("by means of", Some("using"), Kind::Wordiness, false),
    rule("so as to", Some("to"), Kind::Wordiness, false),
    rule("with respect to", Some("regarding"), Kind::Wordiness, false),
    rule("a large number of", Some("many"), Kind::Wordiness, false),
    rule("a small number of", Some("a few"), Kind::Wordiness, false),
];

const fn rule(
    from: &'static str,
    to: Option<&'static str>,
    kind: Kind,
    opening_only: bool,
) -> Rule {
    Rule {
        from,
        to,
        kind,
        opening_only,
    }
}

struct Word {
    range: Range<usize>,
    normalized: String,
}

fn is_joiner(ch: char) -> bool {
    matches!(ch, '\'' | '’' | '-' | '‐' | '‑')
}

fn words(text: &str) -> Vec<Word> {
    let mut found = Vec::new();
    let mut iter = text.char_indices().peekable();
    while let Some((start, ch)) = iter.next() {
        if !ch.is_alphanumeric() {
            continue;
        }
        let mut end = start + ch.len_utf8();
        while let Some(&(i, next)) = iter.peek() {
            if !next.is_alphanumeric() && !is_joiner(next) {
                break;
            }
            iter.next();
            if next.is_alphanumeric() {
                end = i + next.len_utf8();
            } else if !iter
                .peek()
                .is_some_and(|&(_, after)| after.is_alphanumeric())
            {
                break;
            }
        }
        found.push(Word {
            range: start..end,
            normalized: text[start..end]
                .to_lowercase()
                .replace('’', "'")
                .replace(['‐', '‑'], "-"),
        });
    }
    found
}

fn protected_ranges(text: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut cursor = 0;
    let mut previous = None;
    while cursor < text.len() {
        let rest = &text[cursor..];
        let ch = rest.chars().next().unwrap();
        let next = cursor + ch.len_utf8();
        let link_start = !previous.is_some_and(char::is_alphanumeric)
            && ["https://", "http://", "www.", "mailto:"]
                .iter()
                .any(|first| {
                    rest.get(..first.len())
                        .is_some_and(|s| s.eq_ignore_ascii_case(first))
                });
        // Treat whole email addresses as protected, including addresses that
        // begin with a listed style word.
        let email_end = if !link_start
            && ch.is_alphanumeric()
            && !previous.is_some_and(|p: char| {
                p.is_alphanumeric() || matches!(p, '@' | '.' | '_' | '-' | '+')
            }) {
            rest.find(|c: char| !(c.is_alphanumeric() || matches!(c, '@' | '.' | '_' | '-' | '+')))
                .unwrap_or(rest.len())
        } else {
            0
        };
        let is_email = email_end > 0
            && rest[..email_end]
                .split_once('@')
                .is_some_and(|(local, domain)| {
                    !local.is_empty() && domain.trim_end_matches('.').contains('.')
                });
        let close = match ch {
            '“' => Some('”'),
            '‘' => Some('’'),
            '«' => Some('»'),
            '"' | '`' => Some(ch),
            '\'' if !previous.is_some_and(char::is_alphanumeric) => Some(ch),
            '[' => Some(']'),
            '(' => Some(')'),
            '{' => Some('}'),
            _ => None,
        };
        let end = if link_start || is_email {
            let len = if link_start {
                rest.find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '”'))
                    .unwrap_or(rest.len())
            } else {
                email_end
            };
            Some(
                cursor
                    + rest[..len]
                        .trim_end_matches(['.', ',', ';', '!', '?', ')', ']', '}'])
                        .len(),
            )
        } else if let Some(close) = close {
            let bracketed = matches!(ch, '[' | '(' | '{');
            let mut depth = 1;
            text[next..]
                .char_indices()
                .find_map(|(i, c)| {
                    if bracketed && c == ch {
                        depth += 1;
                    } else if c == close {
                        let end = next + i + c.len_utf8();
                        if matches!(ch, '\'' | '‘')
                            && text[end..]
                                .chars()
                                .next()
                                .is_some_and(char::is_alphanumeric)
                        {
                            return None;
                        }
                        depth -= 1;
                        if depth == 0 {
                            return Some(end);
                        }
                    }
                    None
                })
                // An unclosed quotation is still a passage to leave alone.
                .or(Some(text.len()))
        } else {
            None
        };
        if let Some(end) = end.filter(|&end| end > cursor) {
            ranges.push(cursor..end);
            cursor = end;
            previous = text[..cursor].chars().next_back();
        } else {
            cursor = next;
            previous = Some(ch);
        }
    }
    ranges
}

fn overlaps(ranges: &[Range<usize>], candidate: &Range<usize>) -> bool {
    ranges
        .get(ranges.partition_point(|range| range.end <= candidate.start))
        .is_some_and(|range| range.start < candidate.end)
}

fn sentence_ranges(text: &str, protected: &[Range<usize>]) -> Vec<Range<usize>> {
    const ABBREVIATIONS: &[&str] = &[
        "mr", "mrs", "ms", "dr", "prof", "sr", "jr", "st", "vs", "etc", "no", "fig", "e.g", "i.e",
        "a.m", "p.m", "u.s", "u.k", "al", "figs", "ph.d", "vol", "pp", "ed", "eds",
    ];
    let mut ranges = Vec::new();
    let mut start = 0;
    for (i, ch) in text.char_indices() {
        if !matches!(ch, '.' | '!' | '?') || overlaps(protected, &(i..i + 1)) {
            continue;
        }
        let after = &text[i + 1..];
        if !after.chars().next().is_none_or(char::is_whitespace) {
            continue;
        }
        if ch == '.' {
            let previous = text[start..i]
                .rsplit(|c: char| !(c.is_alphabetic() || c == '.'))
                .next()
                .unwrap_or_default();
            if previous.chars().count() == 1
                || ABBREVIATIONS.contains(&previous.to_ascii_lowercase().as_str())
            {
                continue;
            }
        }
        let trimmed = text[start..i + 1].trim_start();
        if !trimmed.is_empty() {
            ranges.push(i + 1 - trimmed.len()..i + 1);
        }
        start = i + 1;
    }
    let tail = &text[start..];
    let trimmed_end = tail.trim_end();
    let trimmed = trimmed_end.trim_start();
    if !trimmed.is_empty() {
        ranges.push(start + trimmed_end.len() - trimmed.len()..start + trimmed_end.len());
    }
    ranges
}

struct Match<'a> {
    rule: &'a Rule,
    range: Range<usize>,
    opening: bool,
}

fn matches<'a>(
    text: &'a str,
    tokens: &[Word],
    sentences: &[Range<usize>],
    protected: &[Range<usize>],
) -> Vec<Match<'a>> {
    let mut found = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let start = tokens[i].range.start;
        let opening = sentences
            .binary_search_by_key(&start, |range| range.start)
            .is_ok();
        let mut hit = None;
        for rule in RULES {
            if rule.opening_only && !opening {
                continue;
            }
            let mut after = i;
            for term in rule.from.split_ascii_whitespace() {
                let Some(token) = tokens.get(after) else {
                    break;
                };
                if token.normalized != term
                    || (after > i
                        && !text[tokens[after - 1].range.end..token.range.start]
                            .bytes()
                            .all(|b| b == b' '))
                {
                    break;
                }
                after += 1;
            }
            if after - i == rule.from.split_ascii_whitespace().count() {
                let range = start..tokens[after - 1].range.end;
                // These forms act as connectors or a draft preface only
                // when punctuation sets them apart from the next clause.
                let next = text[range.end..].trim_start_matches(' ').chars().next();
                if (rule.kind == Kind::Connector && next != Some(','))
                    || (rule.kind == Kind::DraftWrapper
                        && !matches!(next, None | Some(',' | ':' | '.')))
                {
                    continue;
                }
                if !overlaps(protected, &range) {
                    hit = Some((
                        Match {
                            rule,
                            range,
                            opening,
                        },
                        after,
                    ));
                    break;
                }
            }
        }
        if let Some((m, after)) = hit {
            found.push(m);
            i = after;
        } else {
            i += 1;
        }
    }
    found
}

pub fn analyze(text: &str) -> Vec<StyleFinding> {
    if text.len() > MAX_PARAGRAPH_BYTES {
        return Vec::new();
    }
    let protected = protected_ranges(text);
    let sentences = sentence_ranges(text, &protected);
    let tokens = words(text);
    let mut details = BTreeMap::<Kind, Vec<String>>::new();
    for matched in matches(text, &tokens, &sentences, &protected) {
        let excerpts = details.entry(matched.rule.kind).or_default();
        let source = &text[matched.range];
        if excerpts.len() < MAX_EXCERPTS && !excerpts.iter().any(|s| s.eq_ignore_ascii_case(source))
        {
            excerpts.push(source.to_owned());
        }
    }
    for excerpt in phrasing::phrasing_excerpts(text, MAX_EXCERPTS) {
        let wordy = details.entry(Kind::Wordiness).or_default();
        if wordy.len() < MAX_EXCERPTS
            && !wordy.iter().any(|item| item.eq_ignore_ascii_case(&excerpt))
        {
            wordy.push(excerpt);
        }
    }
    let mut findings: Vec<_> = details.into_iter().map(|(kind, excerpts)| {
        let (code, label, message) = match kind {
            Kind::DraftWrapper => ("draft-wrapper", "Draft or chat introduction", "This wording addresses a reader or reviewer outside the document. Check whether it belongs in the final text. The phrase alone says nothing about authorship."),
            Kind::Framing => ("stock-framing", "Stock introduction", "This familiar opening delays the main point. Consider getting to the point sooner while keeping any emphasis that matters."),
            Kind::Connector => ("formal-connector", "Formal transition", "This transition may sound stiff. A simpler connector can keep the relationship between the ideas clear."),
            Kind::Wordiness => ("wordy-phrase", "Wordy phrasing", "A shorter phrase may express the same idea. Check that the revision keeps the original detail and strength."),
            Kind::VagueFraming => ("vague-framing", "Broad or unsupported opening", "This opening makes a broad claim or appeals to common knowledge. Review what the text already supports; add a concrete detail only if you know it is correct."),
        };
        StyleFinding { code, label, message, excerpts }
    }).collect();
    let restructured: Vec<_> = sentences
        .iter()
        .filter(|range| {
            guarded_structure(&text[(*range).clone()], overlaps(&protected, range)).is_some()
        })
        .take(MAX_EXCERPTS)
        .map(|range| {
            let sentence = &text[range.clone()];
            // Keep the evidence brief even if the sentence is very long.
            let end = sentence
                .match_indices(' ')
                .nth(6)
                .map_or(sentence.len(), |(i, _)| i);
            sentence[..end].to_owned()
        })
        .collect();
    if !restructured.is_empty() {
        findings.push(StyleFinding {
            code: "sentence-structure",
            label: "Indirect or joined clauses",
            message: "These clauses may be easier to follow in a different order or as separate sentences. Check that the cause, condition, or contrast is still clear.",
            excerpts: restructured,
        });
    }
    let lengths: Vec<_> = sentences
        .iter()
        .map(|sentence| {
            let start = tokens.partition_point(|word| word.range.start < sentence.start);
            let end = tokens.partition_point(|word| word.range.start < sentence.end);
            end - start
        })
        .collect();
    if lengths.iter().any(|&len| len >= 32) {
        findings.push(StyleFinding { code: "long-sentence", label: "Long sentence", message: "A sentence has at least 32 words. Check whether it can be split without changing how its ideas relate.", excerpts: Vec::new() });
    }
    if lengths.windows(3).any(|group| {
        group.iter().all(|len| (10..=28).contains(len))
            && group.iter().max().unwrap() - group.iter().min().unwrap() <= 3
    }) {
        findings.push(StyleFinding { code: "uniform-rhythm", label: "Similar sentence lengths", message: "Several sentences in a row are nearly the same length. Consider varying the pace if it makes the passage easier to read.", excerpts: Vec::new() });
    }
    if sentences.len() >= 3 {
        let openers: Vec<_> = sentences
            .iter()
            .filter_map(|range| {
                let i = tokens.partition_point(|word| word.range.start < range.start);
                let pair = tokens.get(i..i + 2)?;
                (pair[1].range.end <= range.end).then(|| (&pair[0].normalized, &pair[1].normalized))
            })
            .collect();
        if openers
            .windows(3)
            .any(|group| group[0] == group[1] && group[1] == group[2])
        {
            findings.push(StyleFinding { code: "repeated-opening", label: "Repeated opening", message: "Three sentences start with the same two words. Review whether the repetition helps the reader or makes the prose harder to follow.", excerpts: Vec::new() });
        }
    }
    findings
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn lowercase_head(text: &str) -> String {
    let mut tokens = text.split_ascii_whitespace();
    let head = tokens.next().unwrap_or_default();
    // Lowercase ordinary subject words only. Names, acronyms and "I"
    // should retain the spelling supplied by the author.
    if [
        "You", "We", "They", "He", "She", "It", "The", "A", "An", "This", "That", "These", "Those",
        "No",
    ]
    .contains(&head)
        && !tokens
            .next()
            .is_some_and(|word| word.starts_with(char::is_uppercase))
    {
        format!("{}{}", head.to_ascii_lowercase(), &text[head.len()..])
    } else {
        text.to_owned()
    }
}

fn explicit_subject(text: &str) -> bool {
    words(text).first().is_some_and(|word| {
        matches!(
            word.normalized.as_str(),
            "i" | "you"
                | "we"
                | "they"
                | "he"
                | "she"
                | "it"
                | "the"
                | "a"
                | "an"
                | "this"
                | "that"
                | "these"
                | "those"
                | "no"
        )
    })
}

fn has_scope_risk(clause: &str) -> bool {
    // Without a parser, avoid moving clauses in which reporting, attribution,
    // or an embedded condition could attach to the wrong predicate.
    words(clause).iter().any(|word| {
        matches!(
            word.normalized.as_str(),
            "if" | "unless"
                | "because"
                | "although"
                | "when"
                | "whether"
                | "while"
                | "that"
                | "which"
                | "who"
                | "say"
                | "says"
                | "said"
                | "report"
                | "reports"
                | "reported"
                | "claim"
                | "claims"
                | "claimed"
                | "think"
                | "thinks"
                | "thought"
                | "believe"
                | "believes"
                | "believed"
                | "suggest"
                | "suggests"
                | "suggested"
                | "argue"
                | "argues"
                | "argued"
                | "not"
                | "never"
                | "only"
                | "without"
        )
    })
}

fn has_clear_finite_verb(clause: &str) -> bool {
    // Prefer visible auxiliaries or familiar finite verbs after a short,
    // explicit subject. This is an abstaining heuristic, not a POS tagger.
    const VERBS: &[&str] = &[
        "am", "is", "are", "was", "were", "has", "have", "had", "do", "does", "did", "can",
        "could", "will", "would", "must", "should", "may", "might", "needs", "need", "needed",
        "uses", "use", "used", "gives", "give", "gave", "works", "work", "worked", "helps", "help",
        "helped", "makes", "make", "made", "includes", "include", "included", "keeps", "keep",
        "kept", "provides", "provide", "provided", "shows", "show", "showed", "shows", "requires",
        "require", "required", "takes", "take", "took", "takes", "follows", "follow", "followed",
        "runs", "run", "ran", "starts", "start", "started", "ends", "end", "ended",
    ];
    let tokens = words(clause);
    let Some(head) = tokens.first() else {
        return false;
    };
    let candidates = match head.normalized.as_str() {
        "i" | "you" | "we" | "they" | "he" | "she" | "it" => tokens.get(1..2),
        "the" | "a" | "an" | "this" | "these" | "those" => {
            let limit = tokens
                .iter()
                .skip(1)
                .take(5)
                .position(|word| {
                    matches!(
                        word.normalized.as_str(),
                        "and" | "or" | "with" | "by" | "of" | "in" | "for" | "to" | "from"
                    )
                })
                .map_or(tokens.len().min(6), |i| 1 + i);
            tokens.get(2..limit)
        }
        _ => None,
    };
    candidates.is_some_and(|candidates| {
        candidates
            .iter()
            .any(|word| VERBS.contains(&word.normalized.as_str()))
    })
}

/// Read literal, top-level separators; author-date citations, quotation
/// marks, decimals and parentheticals must not become sentence boundaries.
fn boundaries(text: &str, separator: &str, protected: &[Range<usize>]) -> Vec<usize> {
    text.match_indices(separator)
        .filter_map(|(index, matched)| {
            (!overlaps(protected, &(index..index + matched.len()))).then_some(index)
        })
        .collect()
}

fn begins_instructions(text: &str) -> bool {
    const COMMANDS: &[&str] = &[
        "add",
        "apply",
        "assemble",
        "assess",
        "audit",
        "build",
        "calculate",
        "check",
        "collect",
        "compare",
        "conduct",
        "create",
        "design",
        "develop",
        "document",
        "ensure",
        "estimate",
        "evaluate",
        "examine",
        "extract",
        "identify",
        "implement",
        "include",
        "keep",
        "list",
        "measure",
        "monitor",
        "open",
        "perform",
        "prepare",
        "process",
        "quantify",
        "record",
        "remove",
        "report",
        "review",
        "run",
        "select",
        "test",
        "train",
        "use",
        "validate",
        "verify",
    ];
    let tokens = words(text);
    let head = tokens
        .first()
        .filter(|token| token.normalized == "and")
        .and_then(|_| tokens.get(1))
        .or_else(|| tokens.first());
    head.is_some_and(|token| COMMANDS.contains(&token.normalized.as_str())) && tokens.len() >= 4
}

/// Find an optional, paired participial aside in a named subject. It is
/// skipped only while finding the matrix verb; the rewrite keeps it verbatim.
/// Arbitrary comma-separated modifiers and ambiguous relative clauses do not
/// get this treatment.
fn subject_aside(text: &str, protected: &[Range<usize>]) -> Option<Range<usize>> {
    const PARTICIPLES: &[&str] = &[
        "based",
        "built",
        "carried",
        "collected",
        "computed",
        "conducted",
        "defined",
        "derived",
        "designed",
        "drawn",
        "evaluated",
        "introduced",
        "measured",
        "obtained",
        "published",
        "released",
        "reported",
        "taken",
        "trained",
        "used",
    ];
    let commas = boundaries(text, ", ", protected);
    let [start, end, ..] = commas.as_slice() else {
        return None;
    };
    let subject = &text[..*start];
    let lead = words(subject);
    if !(2..=9).contains(&lead.len())
        || !matches!(
            lead[0].normalized.as_str(),
            "a" | "an" | "the" | "this" | "these" | "those"
        )
        || has_clear_finite_verb(subject)
        || !words(&text[*start + 2..*end])
            .first()
            .is_some_and(|word| PARTICIPLES.contains(&word.normalized.as_str()))
    {
        return None;
    }
    Some(*start..*end + 2)
}

fn academic_statement(text: &str, protected: &[Range<usize>], result_clause: bool) -> bool {
    const STARTERS: &[&str] = &[
        "after", "although", "and", "as", "because", "before", "but", "despite", "even", "given",
        "if", "insofar", "lest", "once", "or", "provided", "rather", "since", "so", "that",
        "though", "to", "unless", "until", "whatever", "when", "whenever", "where", "whereas",
        "whether", "which", "while", "who", "whom", "whose",
    ];
    const FINITES: &[&str] = &[
        "am",
        "are",
        "is",
        "was",
        "were",
        "has",
        "have",
        "had",
        "can",
        "cannot",
        "could",
        "do",
        "does",
        "did",
        "may",
        "might",
        "must",
        "needs",
        "shall",
        "should",
        "will",
        "would",
        "attain",
        "attains",
        "attained",
        "become",
        "becomes",
        "became",
        "began",
        "begin",
        "begins",
        "belong",
        "belongs",
        "call",
        "calls",
        "called",
        "carry",
        "carries",
        "carried",
        "cause",
        "causes",
        "caused",
        "contain",
        "contains",
        "contained",
        "comprise",
        "comprises",
        "comprised",
        "consist",
        "consists",
        "consisted",
        "depend",
        "depends",
        "depended",
        "demonstrate",
        "demonstrates",
        "demonstrated",
        "determine",
        "determines",
        "determined",
        "differ",
        "differs",
        "differed",
        "distinguish",
        "distinguishes",
        "distinguished",
        "emerge",
        "emerges",
        "emerged",
        "end",
        "ends",
        "ended",
        "exist",
        "exists",
        "existed",
        "fall",
        "falls",
        "fell",
        "find",
        "finds",
        "found",
        "fit",
        "fits",
        "fitted",
        "force",
        "forces",
        "forced",
        "give",
        "gives",
        "gave",
        "grow",
        "grows",
        "grew",
        "help",
        "helps",
        "helped",
        "hold",
        "holds",
        "held",
        "identify",
        "identifies",
        "identified",
        "include",
        "includes",
        "included",
        "increase",
        "increases",
        "increased",
        "keep",
        "keeps",
        "kept",
        "leave",
        "leaves",
        "left",
        "lie",
        "lies",
        "lay",
        "look",
        "looks",
        "looked",
        "make",
        "makes",
        "made",
        "match",
        "matches",
        "matched",
        "mean",
        "means",
        "meant",
        "measure",
        "measures",
        "measured",
        "model",
        "models",
        "modelled",
        "need",
        "needed",
        "offer",
        "offers",
        "offered",
        "outperform",
        "outperforms",
        "outperformed",
        "pass",
        "passes",
        "passed",
        "perform",
        "performs",
        "performed",
        "place",
        "places",
        "placed",
        "produce",
        "produces",
        "produced",
        "provide",
        "provides",
        "provided",
        "reach",
        "reaches",
        "reached",
        "reduce",
        "reduces",
        "reduced",
        "remain",
        "remains",
        "remained",
        "require",
        "requires",
        "required",
        "return",
        "returns",
        "returned",
        "rise",
        "rises",
        "rose",
        "run",
        "runs",
        "ran",
        "separate",
        "separates",
        "separated",
        "serve",
        "serves",
        "served",
        "show",
        "shows",
        "showed",
        "stay",
        "stays",
        "stayed",
        "suggest",
        "suggests",
        "suggested",
        "support",
        "supports",
        "supported",
        "take",
        "takes",
        "took",
        "train",
        "trains",
        "trained",
        "treat",
        "treats",
        "treated",
        "use",
        "uses",
        "used",
        "work",
        "works",
        "worked",
        "yield",
        "yields",
        "yielded",
    ];
    let aside = subject_aside(text, protected);
    let tokens = words(text);
    let visible: Vec<_> = tokens
        .iter()
        .filter(|token| {
            !overlaps(protected, &token.range)
                && !aside
                    .as_ref()
                    .is_some_and(|aside| aside.contains(&token.range.start))
        })
        .collect();
    let Some(head) = visible.first() else {
        return false;
    };
    if visible.len() < 4 || STARTERS.contains(&head.normalized.as_str()) {
        return false;
    }
    if visible.iter().any(|token| {
        matches!(
            token.normalized.as_str(),
            "if" | "unless"
                | "whenever"
                | "say"
                | "says"
                | "said"
                | "report"
                | "reports"
                | "claim"
                | "claims"
                | "claimed"
                | "argue"
                | "argues"
                | "argued"
        )
    }) {
        // Leave the scope of a condition, or an attribution, where it was.
        return false;
    }
    if result_clause && begins_instructions(text) {
        return false;
    }
    visible
        .iter()
        .skip(1)
        .take(14)
        .take_while(|token| {
            !matches!(
                token.normalized.as_str(),
                "which" | "that" | "who" | "whose"
            )
        })
        .any(|token| FINITES.contains(&token.normalized.as_str()))
}

/// Two findings can stand alone if both still explicitly belong to the same
/// reporting source. Keep the cited claim text and all numeric spans in order.
fn split_reported_findings(body: &str, protected: &[Range<usize>]) -> Option<String> {
    const SOURCES: &[&str] = &[
        "analysis",
        "audit",
        "evaluation",
        "experiment",
        "measurement",
        "report",
        "review",
        "study",
        "survey",
        "test",
        "trial",
    ];
    const REPORTING: &[&str] = &[
        "confirmed",
        "concluded",
        "demonstrated",
        "found",
        "indicated",
        "noted",
        "observed",
        "reported",
        "showed",
        "suggested",
    ];
    let separators = boundaries(body, ", and that ", protected);
    let [split] = separators.as_slice() else {
        return None;
    };
    let left = &body[..*split];
    let right = &body[*split + ", and that ".len()..];
    let report_words = words(left);
    let [article, source, ..] = report_words.as_slice() else {
        return None;
    };
    if !matches!(article.normalized.as_str(), "a" | "an" | "the" | "this")
        || !SOURCES.contains(&source.normalized.as_str())
    {
        return None;
    }
    let mut attribution = report_words.windows(2).filter_map(|pair| {
        let [verb, that] = pair else { return None };
        (REPORTING.contains(&verb.normalized.as_str())
            && that.normalized == "that"
            && !overlaps(protected, &(verb.range.start..that.range.end)))
        .then_some((verb, that))
    });
    let (verb, that) = attribution.next()?;
    if attribution.next().is_some() {
        return None;
    }
    // Refuse nested complement markers, alternatives and modifiers that may
    // scope over both findings (e.g. "the study only found that ...").
    let lead = &left[..verb.range.start];
    let claim = left[that.range.end..].trim_start();
    if has_scope_risk(lead)
        || !meaning_markers(&expanded_tokens(lead)).is_empty()
        || [claim, right].iter().any(|part| {
            let protection = protected_ranges(part);
            !boundaries(part, ", that ", &protection).is_empty()
                || !boundaries(part, " that ", &protection).is_empty()
                || !academic_statement(part, &protection, true)
        })
    {
        return None;
    }
    Some(format!(
        "{left}. The {} also {} that {right}.",
        source.normalized, verb.normalized
    ))
}

fn split_academic_sentence(sentence: &str) -> Option<String> {
    let body = sentence.strip_suffix('.')?;
    if body.contains(['\n', '\r', '\t']) || words(body).len() < 22 {
        return None;
    }
    let protected = protected_ranges(body);
    if !boundaries(body, ": ", &protected).is_empty() {
        return None;
    }
    if let Some(split) = split_reported_findings(body, &protected) {
        return Some(split);
    }
    let semicolons = boundaries(body, "; ", &protected);
    if !semicolons.is_empty() {
        let mut pieces = Vec::with_capacity(semicolons.len() + 1);
        let mut start = 0;
        for index in semicolons {
            pieces.push(&body[start..index]);
            start = index + "; ".len();
        }
        pieces.push(&body[start..]);
        let instructions = pieces.iter().all(|part| begins_instructions(part));
        let statements = pieces.len() == 2
            && pieces
                .iter()
                .all(|part| academic_statement(part, &protected_ranges(part), true));
        if instructions || statements {
            return Some(format!(
                "{}.",
                pieces
                    .iter()
                    .map(|part| capitalize(part))
                    .collect::<Vec<_>>()
                    .join(". ")
            ));
        }
    }
    for (separator, connector) in [
        (", which means that ", "This means that"),
        (", so ", "So"),
        (", but ", "But"),
        (", yet ", "Yet"),
        (", whereas ", "By contrast,"),
        (", which means ", "This means"),
    ] {
        let positions = boundaries(body, separator, &protected);
        let [index] = positions.as_slice() else {
            continue;
        };
        let first = &body[..*index];
        let second = &body[*index + separator.len()..];
        if second.starts_with("that ")
            || second.starts_with("as ")
            || !academic_statement(first, &protected_ranges(first), false)
            || !academic_statement(second, &protected_ranges(second), true)
        {
            continue;
        }
        // Keep the explicit logical connector and leave the cited wording,
        // data values and clause order untouched.
        return Some(format!("{first}. {connector} {second}."));
    }
    None
}

fn structural_candidates(sentence: &str, is_protected: bool) -> impl Iterator<Item = String> + '_ {
    let rules: [fn(&str) -> Option<String>; 9] = [
        full_review::revise_sentence,
        restructure::revise_sentence,
        split_academic_sentence,
        lists::revise_sentence,
        syntax::revise_sentence,
        clause_variation::revise_sentence,
        measurement::revise_sentence,
        coverage::revise_sentence,
        quantities::revise_sentence,
    ];
    let complete_split = quantities::split_count_and_window(sentence)
        .filter(|draft| protected_details_match(sentence, draft));
    let prefer_complete_split = complete_split.is_some();
    let alternatives = rules
        .into_iter()
        .filter_map(move |rule| rule(sentence))
        .chain(std::iter::once_with(move || structural_rewrite(sentence, is_protected)).flatten())
        .filter(move |revised| revised != sentence && protected_details_match(sentence, revised));
    // If this template identifies three complete claims, retain all three
    // boundaries rather than competing with the generic connector split.
    complete_split
        .into_iter()
        .chain(alternatives.take(if prefer_complete_split { 0 } else { usize::MAX }))
}

fn reframe_claim(sentence: &str) -> Option<String> {
    claim_restructure::revise_sentence(sentence)
        .or_else(|| finding_restructure::revise_sentence(sentence))
        .or_else(|| contributions::revise_sentence(sentence))
        .or_else(|| literature_claims::revise_sentence(sentence))
}

fn guarded_structure(sentence: &str, is_protected: bool) -> Option<String> {
    reframe_claim(sentence).or_else(|| structural_candidates(sentence, is_protected).next())
}

fn structural_rewrite(sentence: &str, is_protected: bool) -> Option<String> {
    // These templates require simple, standalone declarative prose. Leave
    // numbers, nested clauses, questions, citations and quotations alone.
    if is_protected
        || sentence.contains(['\n', '\r', '\t', ':', '—', '–'])
        || sentence.chars().any(char::is_numeric)
    {
        return None;
    }
    let body = sentence.strip_suffix('.')?;
    if body.contains(['.', '?', '!']) {
        return None;
    }
    if let Some(after) = body
        .strip_prefix("The reason ")
        .or_else(|| body.strip_prefix("the reason "))
    {
        let after = after.strip_prefix("that ").unwrap_or(after);
        if !after.contains([',', ';']) && after.matches(" is that ").count() == 1 {
            let (claim, reason) = after.split_once(" is that ")?;
            if explicit_subject(claim)
                && explicit_subject(reason)
                && words(claim).len() >= 3
                && words(reason).len() >= 3
                && !has_scope_risk(claim)
                && !has_scope_risk(reason)
                && meaning_markers(&expanded_tokens(claim)).is_empty()
            {
                return Some(format!(
                    "{} because {}.",
                    capitalize(claim),
                    lowercase_head(reason)
                ));
            }
        }
    }
    if let Some(after) = body
        .strip_prefix("If ")
        .or_else(|| body.strip_prefix("if "))
    {
        if after.matches(',').count() == 1 && !after.contains(';') {
            let (condition, result) = after.split_once(", then ")?;
            if explicit_subject(condition)
                && explicit_subject(result)
                && words(condition).len() >= 3
                && words(result).len() >= 3
                && !has_scope_risk(condition)
                && !has_scope_risk(result)
            {
                return Some(format!(
                    "{} if {}.",
                    capitalize(result),
                    lowercase_head(condition)
                ));
            }
        }
    }
    for (prefix, connector) in [("Because ", "because"), ("Although ", "although")] {
        if let Some(after) = body.strip_prefix(prefix) {
            if after.matches(',').count() == 1 && !after.contains(';') {
                let (dependent, result) = after.split_once(", ")?;
                if explicit_subject(dependent)
                    && explicit_subject(result)
                    && words(dependent).len() >= 3
                    && words(result).len() >= 3
                    && !has_scope_risk(dependent)
                    && !has_scope_risk(result)
                {
                    return Some(format!(
                        "{} {connector} {}.",
                        capitalize(result),
                        lowercase_head(dependent)
                    ));
                }
            }
        }
    }
    if let Some((first, second)) = body.split_once("; ") {
        let marker = [
            "however, ",
            "therefore, ",
            "as a result, ",
            "furthermore, ",
            "moreover, ",
            "for example, ",
        ]
        .into_iter()
        .find(|marker| second.starts_with(marker));
        if !second.contains(';')
            && !first.contains(',')
            && explicit_subject(first)
            && !has_scope_risk(first)
            && words(first).len() >= 6
            && marker.is_some_and(|marker| explicit_subject(&second[marker.len()..]))
        {
            return Some(format!("{first}. {}.", capitalize(second)));
        }
    }
    if words(body).len() >= 28 {
        for (separator, conjunction) in [("; ", ""), (", but ", "But "), (", and ", "And ")] {
            if body.matches(separator).count() != 1 {
                continue;
            }
            let (first, second) = body.split_once(separator)?;
            if [first, second].iter().any(|clause| {
                clause.contains([',', ';'])
                    || has_scope_risk(clause)
                    || !has_clear_finite_verb(clause)
            }) || words(first).len() < 13
                || words(second).len() < 7
            {
                continue;
            }
            let second = if conjunction.is_empty() {
                capitalize(second)
            } else {
                second.to_owned()
            };
            return Some(format!("{first}. {conjunction}{second}."));
        }
    }
    None
}

#[cfg(test)]
fn rewrite(text: &str) -> String {
    rewrite_with_kind(text).0
}

#[cfg(test)]
#[test]
fn identifies_copyedits_by_the_rules_that_actually_changed_the_draft() {
    assert_eq!(
        rewrite_with_kind("Thereafter").1,
        Some(SuggestionKind::Copyedit)
    );
    assert_eq!(rewrite_with_kind("The engine ran normally during the first test; however, it lost power on the next run.").1, Some(SuggestionKind::Structural));
    assert_eq!(rewrite_with_kind("Keep the research records.").1, None);
}

#[derive(Clone, Serialize)]
pub struct SentenceReview {
    pub original: String,
    pub revised: String,
    pub kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<&'static str>,
}

impl SentenceReview {
    pub(super) fn mark_unchanged(&mut self, reason: &'static str) {
        self.revised.clone_from(&self.original);
        self.kind = "unchanged";
        self.reason = Some(reason);
    }
}

pub fn unchanged_sentences(text: &str) -> Vec<SentenceReview> {
    sentence_ranges(text, &protected_ranges(text))
        .into_iter()
        .map(|range| {
            let original = text[range].to_owned();
            SentenceReview {
                revised: original.clone(),
                original,
                kind: "unchanged",
                reason: Some("rule"),
            }
        })
        .collect()
}

pub(super) fn parse_suggestions(sentences: &[&str]) -> Result<Vec<Option<String>>, ()> {
    parser::propose(sentences)
}

pub(super) fn assemble_review(text: &str, review: &[SentenceReview]) -> Option<String> {
    let result = assemble_rows(text, review)?;
    protected_details_match(text, &result).then_some(result)
}

fn assemble_rows(text: &str, review: &[SentenceReview]) -> Option<String> {
    let ranges = sentence_ranges(text, &protected_ranges(text));
    if ranges.len() != review.len() {
        return None;
    }
    let mut result = String::with_capacity(text.len());
    let mut last = 0;
    for (range, row) in ranges.into_iter().zip(review) {
        if text[range.clone()] != row.original {
            return None;
        }
        result.push_str(&text[last..range.start]);
        result.push_str(&row.revised);
        last = range.end;
    }
    result.push_str(&text[last..]);
    Some(result)
}

pub(super) fn fit_single_sentence(
    text: &str,
    review: &[SentenceReview],
    kind: &str,
    glossary: Option<&Glossary>,
    supports: &dyn Fn(&str) -> bool,
) -> Option<(String, Vec<SentenceReview>)> {
    let ranges = sentence_ranges(text, &protected_ranges(text));
    for (index, (range, row)) in ranges.into_iter().zip(review).enumerate() {
        if row.kind != kind || text[range.clone()] != row.original {
            continue;
        }
        let mut candidate = text.to_owned();
        candidate.replace_range(range, &row.revised);
        if supports(&candidate) && protected_details_match_with_terms(text, &candidate, glossary) {
            let mut rows = review.to_vec();
            for (other, row) in rows.iter_mut().enumerate() {
                if other != index && row.kind != "unchanged" {
                    row.mark_unchanged("format");
                }
            }
            return Some((candidate, rows));
        }
    }
    None
}

pub(super) fn terminology_findings(
    text: &str,
    glossary: &Glossary,
) -> impl Iterator<Item = StyleFinding> {
    let technical = jargon::explanations(text)
        .into_iter()
        .map(|(term, explanation)| StyleFinding {
            code: "technical-term",
            label: "Technical term",
            message: explanation,
            excerpts: vec![term],
        });
    let abbreviations = [
        StyleFinding {
            code: "abbreviation",
            label: "Abbreviation to expand",
            message: "Spell out the first use in this paragraph and include its abbreviation in parentheses.",
            excerpts: glossary.excerpts(text, MAX_EXCERPTS),
        },
        StyleFinding {
            code: "unresolved-abbreviation",
            label: "Abbreviation to define",
            message: "Check what this abbreviation means and spell it out for the reader.",
            excerpts: glossary.unresolved_excerpts(text, MAX_EXCERPTS),
        },
    ]
    .into_iter()
    .filter(|finding| !finding.excerpts.is_empty());
    technical.chain(abbreviations)
}

pub(super) fn refine_terminology(
    original: &str,
    text: &mut String,
    kind: &mut Option<SuggestionKind>,
    review: &mut [SentenceReview],
    glossary: &Glossary,
) {
    // Abbreviations can introduce new technical terms. Apply each pass to
    // the current draft and retain its mapping to the original sentences.
    let edits = glossary.edits(text);
    let expanded = apply_term_edits(original, text, review, edits, glossary);
    let edits = jargon::edits(text);
    let explained = apply_term_edits(original, text, review, edits, glossary);
    if (expanded || explained) && kind.is_none() {
        *kind = Some(SuggestionKind::Copyedit);
    }
}

fn apply_term_edits(
    original: &str,
    text: &mut String,
    review: &mut [SentenceReview],
    edits: Vec<(Range<usize>, String)>,
    glossary: &Glossary,
) -> bool {
    if edits.is_empty() {
        return false;
    }
    let mut edits = edits.into_iter().peekable();
    let mut candidate_rows = review.to_vec();
    let mut original_end = 0;
    let mut revised_end = 0;
    for (range, row) in sentence_ranges(original, &protected_ranges(original))
        .into_iter()
        .zip(&mut candidate_rows)
    {
        let revised_start = revised_end + (range.start - original_end);
        revised_end = revised_start + row.revised.len();
        original_end = range.end;
        let mut replacements = Vec::new();
        while let Some((span, replacement)) = edits.next_if(|(span, _)| span.end <= revised_end) {
            if span.start >= revised_start {
                replacements.push((
                    span.start - revised_start..span.end - revised_start,
                    replacement,
                ));
            }
        }
        for (span, replacement) in replacements.into_iter().rev() {
            row.revised.replace_range(span, &replacement);
        }
        if row.kind == "unchanged" && row.original != row.revised {
            row.kind = "copyedit";
            row.reason = None;
        }
    }
    let Some(candidate) = assemble_rows(original, &candidate_rows) else {
        return false;
    };
    if candidate.len() > MAX_PARAGRAPH_BYTES
        || candidate == *text
        || !protected_details_match_with_terms(original, &candidate, Some(glossary))
    {
        return false;
    }
    *text = candidate;
    review.clone_from_slice(&candidate_rows);
    true
}

#[cfg(test)]
#[test]
fn sentence_review_covers_the_original_even_when_only_one_sentence_changes() {
    let source = "Keep the research records.  The engine ran normally during the first test; however, it lost power on the next run.";
    let (draft, kind, review) = review_sentences(source, true);
    assert_eq!(kind, Some(SuggestionKind::Structural));
    assert_eq!(review.len(), 2);
    assert_eq!(review[0].kind, "unchanged");
    assert_eq!(review[0].reason, Some("rule"));
    assert_eq!(review[1].kind, "structural");
    assert_eq!(
        format!("{}  {}", review[0].revised, review[1].revised),
        draft
    );
    assert_eq!(review_sentences(source, false).0, source);
}

#[cfg(test)]
fn rewrite_with_kind(text: &str) -> (String, Option<SuggestionKind>) {
    let (text, kind, _) = review_sentences(text, true);
    (text, kind)
}

struct SentenceShape {
    words: usize,
    opening: Vec<String>,
}

impl SentenceShape {
    fn from_text(text: &str) -> Self {
        let tokens = words(text);
        Self {
            words: tokens.len(),
            opening: tokens.into_iter().take(3).map(|w| w.normalized).collect(),
        }
    }

    fn contrast(&self, next: &Self) -> i32 {
        let repeated = self
            .opening
            .iter()
            .zip(&next.opening)
            .take_while(|(left, right)| left == right)
            .count() as i32;
        // A modest difference in length adds rhythm. Cap this contribution
        // so an extreme length difference never earns a higher preference.
        self.words.abs_diff(next.words).min(8) as i32 - repeated * 4
    }
}

fn choose_structure(
    source: &str,
    protected: bool,
    previous: Option<&SentenceShape>,
    next: Option<&SentenceShape>,
) -> Option<String> {
    // Prefer an explicit reframe to punctuation-only alternatives. Keep the
    // more specific complete split for its counted findings and time window.
    if let Some(revised) = reframe_claim(source) {
        if quantities::split_count_and_window(source).is_none() {
            return Some(revised);
        }
    }
    let mut candidates = structural_candidates(source, protected);
    let first = candidates.next()?;
    let Some(second) = candidates.next() else {
        return Some(first);
    };
    let score = |candidate: &str| {
        let mut shapes = sentence_ranges(candidate, &protected_ranges(candidate))
            .into_iter()
            .map(|range| SentenceShape::from_text(&candidate[range]));
        let Some(mut right) = shapes.next() else {
            return i32::MIN;
        };
        let mut score = previous.map_or(0, |left| left.contrast(&right));
        for following in shapes {
            score += right.contrast(&following);
            right = following;
        }
        score + next.map_or(0, |next| right.contrast(next))
    };
    let mut best_score = score(&first);
    let mut best = first;
    for candidate in std::iter::once(second).chain(candidates) {
        let candidate_score = score(&candidate);
        if candidate_score > best_score {
            best = candidate;
            best_score = candidate_score;
        }
    }
    Some(best)
}

fn reframe_parsed_sentences(source: &str, parsed: String) -> String {
    let mut revised = String::with_capacity(parsed.len());
    let mut end = 0;
    for range in sentence_ranges(&parsed, &protected_ranges(&parsed)) {
        let sentence = &parsed[range.clone()];
        revised.push_str(&parsed[end..range.start]);
        match reframe_claim(sentence) {
            Some(reframed) => revised.push_str(&reframed),
            None => revised.push_str(sentence),
        }
        end = range.end;
    }
    revised.push_str(&parsed[end..]);
    if revised != parsed && protected_details_match(&parsed, &revised) {
        revised
    } else {
        // Some rules need both clauses together, such as introducing a
        // research gap before the contrast that explains it.
        claim_restructure::reframe_capability_gap(source).unwrap_or(parsed)
    }
}

#[cfg(test)]
#[test]
fn chooses_a_different_sentence_opening_when_the_lead_repeats() {
    let source = "A second measurement, taken across five stations, found that the error rate rose from 12.1 in 2012 to 17.5 in 2024, so a model trained once does not stay current.";
    let mut alternatives = structural_candidates(source, false);
    let moved = alternatives.next().unwrap();
    let split = alternatives.next().unwrap();
    assert!(moved.starts_with("Taken across five stations,"));
    assert!(split.contains(". So a model"));
    let previous = SentenceShape::from_text(
        "Taken across five stations, the earlier measurement showed a decline.",
    );
    let next = SentenceShape::from_text(
        "The report gives more detail about each measure and the results.",
    );
    assert_eq!(
        choose_structure(source, false, Some(&previous), Some(&next)),
        Some(split)
    );
}

/// Each entry refers to one original sentence, even when the replacement
/// splits it into several. The same entries assemble the actual draft.
pub fn review_sentences(
    text: &str,
    allow_structure: bool,
) -> (String, Option<SuggestionKind>, Vec<SentenceReview>) {
    let protected = protected_ranges(text);
    let sentences = sentence_ranges(text, &protected);
    let mut draft = String::with_capacity(text.len());
    let mut review = Vec::with_capacity(sentences.len());
    let mut last = 0;
    let mut kind = None;
    let mut sentences = sentences.into_iter().peekable();
    let mut previous = None;
    while let Some(sentence) = sentences.next() {
        let source = &text[sentence.clone()];
        draft.push_str(&text[last..sentence.start]);
        let structural = if allow_structure {
            let context = &text[..sentence.start];
            quantities::clarify_design_properties(source, context)
                .or_else(|| coverage::name_combination(source, context))
                .or_else(|| {
                    let next = sentences
                        .peek()
                        .map(|range| SentenceShape::from_text(&text[range.clone()]));
                    choose_structure(
                        source,
                        overlaps(&protected, &sentence),
                        previous.as_ref(),
                        next.as_ref(),
                    )
                })
        } else {
            None
        };
        let changed_structure = structural.is_some();
        let revised = copyedit(source, structural.unwrap_or_else(|| source.to_owned()));
        let row_kind = if revised == source {
            "unchanged"
        } else if changed_structure {
            kind = Some(SuggestionKind::Structural);
            "structural"
        } else {
            if kind.is_none() {
                kind = Some(SuggestionKind::Copyedit);
            }
            "copyedit"
        };
        draft.push_str(&revised);
        if allow_structure {
            previous = sentence_ranges(&revised, &protected_ranges(&revised))
                .last()
                .map(|range| SentenceShape::from_text(&revised[range.clone()]));
        }
        last = sentence.end;
        review.push(SentenceReview {
            original: source.into(),
            revised,
            kind: row_kind,
            reason: (row_kind == "unchanged").then_some("rule"),
        });
    }
    draft.push_str(&text[last..]);
    if !protected_details_match(text, &draft) {
        for row in &mut review {
            row.mark_unchanged("rule");
        }
        return (text.into(), None, review);
    }
    (draft, kind, review)
}

fn copyedit(text: &str, structural: String) -> String {
    let protected = protected_ranges(&structural);
    let sentences = sentence_ranges(&structural, &protected);
    let tokens = words(&structural);
    let mut rewritten = String::with_capacity(structural.len());
    let mut previous = 0;
    for matched in matches(&structural, &tokens, &sentences, &protected) {
        let Some(to) = matched.rule.to else {
            continue;
        };
        let source = &structural[matched.range.clone()];
        // Avoid changing a name, acronym or title-style label.
        if source.chars().skip(1).any(char::is_uppercase) {
            continue;
        }
        let mut end = matched.range.end;
        let replacement = if to.is_empty() {
            let tail = structural[end..].trim_start_matches(' ');
            end += structural[end..].len() - tail.len();
            let Some(first) = tail.chars().next().filter(|c| c.is_alphabetic()) else {
                continue;
            };
            if overlaps(&protected, &(end..end + first.len_utf8())) {
                continue;
            }
            end += first.len_utf8();
            first.to_uppercase().collect()
        } else if matched.opening || source.starts_with(char::is_uppercase) {
            capitalize(to)
        } else {
            to.to_owned()
        };
        if matched.range.start < previous {
            continue;
        }
        rewritten.push_str(&structural[previous..matched.range.start]);
        rewritten.push_str(&replacement);
        previous = end;
    }
    rewritten.push_str(&structural[previous..]);
    if !protected_details_match(&structural, &rewritten) {
        rewritten = structural;
    }
    let phrased = phrasing::rewrite_phrasing(&rewritten);
    if protected_details_match(text, &phrased) {
        phrased
    } else if protected_details_match(text, &rewritten) {
        rewritten
    } else {
        text.to_owned()
    }
}

fn expanded_tokens(text: &str) -> Vec<String> {
    let mut result = Vec::new();
    for word in words(text) {
        if let Some(stem) = word.normalized.strip_suffix("n't") {
            result.push(
                match stem {
                    "ca" => "can",
                    "wo" => "will",
                    "sha" => "shall",
                    other => other,
                }
                .to_owned(),
            );
            result.push("not".to_owned());
        } else if word.normalized == "cannot" {
            result.extend(["can".to_owned(), "not".to_owned()]);
        } else if let Some((stem, suffix)) = word.normalized.rsplit_once('\'') {
            let expansion = match suffix {
                "re" => "are",
                "ve" => "have",
                "ll" => "will",
                "m" => "am",
                _ => "",
            };
            if expansion.is_empty() {
                result.push(word.normalized);
            } else {
                result.extend([stem.to_owned(), expansion.to_owned()]);
            }
        } else {
            result.push(word.normalized);
        }
    }
    result
}

fn overlap_score<T: Ord>(
    before: impl IntoIterator<Item = T>,
    after: impl IntoIterator<Item = T>,
) -> Option<f64> {
    let mut counts = BTreeMap::new();
    let mut denominator = 0;
    for key in before {
        *counts.entry(key).or_insert(0) += 1;
        denominator += 1;
    }
    let mut overlap = 0;
    for key in after {
        denominator += 1;
        if let Some(n) = counts.get_mut(&key).filter(|n| **n > 0) {
            *n -= 1;
            overlap += 1;
        }
    }
    (denominator > 0).then(|| 2.0 * overlap as f64 / denominator as f64)
}

fn numeric_details(text: &str) -> Vec<String> {
    const UNITS: &[&str] = &[
        "%", "°C", "°F", "kg", "mg", "µg", "g", "lb", "lbs", "oz", "mm", "cm", "km", "m", "in",
        "ft", "mi", "mL", "ml", "L", "l", "Hz", "kHz", "MHz", "GHz", "GB", "MB", "KB", "GiB",
        "MiB", "ms", "s", "kW", "W", "V", "Ah", "mAh", "USD", "EUR", "GBP", "NGN",
    ];
    let chars: Vec<_> = text.char_indices().collect();
    let mut position = 0;
    let mut details = Vec::new();
    while position < chars.len() {
        if !chars[position].1.is_numeric() {
            position += 1;
            continue;
        }
        let mut start_index = position;
        while start_index > 0
            && matches!(
                chars[start_index - 1].1,
                '-' | '+' | '−' | '$' | '£' | '€' | '₦'
            )
        {
            start_index -= 1;
        }
        let start = chars[start_index].0;
        position += 1;
        while position < chars.len() {
            let ch = chars[position].1;
            if ch.is_alphanumeric()
                || matches!(ch, '%' | '°')
                || (matches!(
                    ch,
                    '.' | ',' | ':' | '/' | '-' | '–' | '−' | '+' | '\u{202f}' | '\u{00a0}'
                ) && chars
                    .get(position + 1)
                    .is_some_and(|(_, next)| next.is_numeric()))
            {
                position += 1;
            } else {
                break;
            }
        }
        let end = chars.get(position).map_or(text.len(), |item| item.0);
        let mut detail = text[start..end].to_owned();
        let tail = text[end..].trim_start_matches([' ', '\u{202f}', '\u{00a0}']);
        let unit_end = tail
            .find(|c: char| !(c.is_alphabetic() || matches!(c, '%' | '°')))
            .unwrap_or(tail.len());
        let unit = &tail[..unit_end];
        if UNITS.contains(&unit) && !detail.ends_with('%') {
            detail.push_str(unit);
        }
        details.push(detail);
    }
    details
}

fn meaning_markers(tokens: &[String]) -> BTreeMap<&str, usize> {
    const TERMS: &[&str] = &[
        "not",
        "no",
        "never",
        "neither",
        "nor",
        "without",
        "only",
        "all",
        "none",
        "every",
        "some",
        "unless",
        "except",
        "at least",
        "at most",
        "more than",
        "less than",
        "may",
        "might",
        "could",
        "must",
        "should",
        "shall",
        "can",
        "will",
        "would",
        "whether",
        "if",
        "need to",
        "have to",
    ];
    let mut counts = BTreeMap::new();
    for (i, token) in tokens.iter().enumerate() {
        for &term in TERMS {
            let matched = match term.split_once(' ') {
                Some((start, end)) => {
                    token == start && tokens.get(i + 1).is_some_and(|next| next == end)
                }
                None => token == term,
            };
            if matched {
                *counts.entry(term).or_insert(0) += 1;
            }
        }
    }
    counts
}

fn literals(text: &str) -> BTreeMap<&str, usize> {
    let mut result = BTreeMap::new();
    for range in protected_ranges(text) {
        *result.entry(&text[range]).or_insert(0) += 1;
    }
    result
}

fn protected_details_match(original: &str, revised: &str) -> bool {
    protected_details_match_with_terms(original, revised, None)
}

fn protected_details_match_with_terms(
    original: &str,
    revised: &str,
    glossary: Option<&Glossary>,
) -> bool {
    original == revised
        || (numeric_details(original) == numeric_details(revised)
            && meaning_markers(&expanded_tokens(original))
                == meaning_markers(&expanded_tokens(revised))
            && literals_match(original, revised, glossary))
}

fn literals_match(original: &str, revised: &str, glossary: Option<&Glossary>) -> bool {
    glossary.map_or_else(
        || literals(original) == literals(revised),
        |glossary| glossary.literals_match(original, revised),
    )
}

pub fn similarity(original: &str, revised: &str) -> Similarity {
    compare_text(original, revised, None)
}

pub(super) fn compare_text(
    original: &str,
    revised: &str,
    glossary: Option<&Glossary>,
) -> Similarity {
    if original == revised {
        return Similarity {
            score: 100,
            protected_details_match: true,
            notes: Vec::new(),
        };
    }
    if original.len() > MAX_PARAGRAPH_BYTES || revised.len() > MAX_PARAGRAPH_BYTES {
        return Similarity { score: 0, protected_details_match: false, notes: vec!["This paragraph is too long for a reliable local comparison. Review the changes manually.".to_owned()] };
    }
    let before = expanded_tokens(original);
    let after = expanded_tokens(revised);
    let word_overlap = overlap_score(&before, &after).unwrap_or(0.0);
    let phrase_overlap = overlap_score(before.windows(2), after.windows(2)).unwrap_or(word_overlap);
    let score = (100.0 * (0.8 * word_overlap + 0.2 * phrase_overlap)).round() as u8;
    let mut notes = Vec::new();
    if numeric_details(original) != numeric_details(revised) {
        notes.push(
            "Numbers, dates, or units changed or moved. Check the values against the original."
                .to_owned(),
        );
    }
    if meaning_markers(&before) != meaning_markers(&after) {
        notes.push("Words that express conditions, negation, scope, or certainty changed. Check that the intended claim still holds.".to_owned());
    }
    if !literals_match(original, revised, glossary) {
        notes.push("A quotation, bracketed passage, link, or email address changed. Compare it with the original.".to_owned());
    }
    Similarity {
        score,
        protected_details_match: notes.is_empty(),
        notes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simplifies_the_exercise_example_without_inventing_strength_or_details() {
        let original = "Furthermore, implementing regular exercise routines is pivotal for maintaining optimal cardiovascular health and mitigating stress levels in modern individuals.";
        let revised = rewrite(original);
        assert_eq!(revised, "Also, implementing regular exercise routines is key to maintaining optimal cardiovascular health and mitigating stress levels in modern individuals.");
        let findings = analyze(original);
        assert!(findings
            .iter()
            .any(|f| f.excerpts.contains(&"Furthermore".into())));
        assert!(similarity(original, &revised).protected_details_match);
    }

    #[test]
    fn changes_selected_sentence_structures_without_discarding_conditions_or_modals() {
        let original = "The reason the pump stopped is that the fuse blew. If we leave early, then we can avoid traffic.";
        let revised = rewrite(original);
        assert_eq!(
            revised,
            "The pump stopped because the fuse blew. We can avoid traffic if we leave early."
        );
        assert!(similarity(original, &revised).protected_details_match);
        assert_eq!(
            rewrite("The reason to pause is that the pump stopped."),
            "The reason to pause is that the pump stopped."
        );
    }

    #[test]
    fn moves_simple_conditions_and_causes_without_moving_embedded_ones() {
        assert_eq!(
            rewrite("Because the fuse blew, the pump stopped running."),
            "The pump stopped running because the fuse blew."
        );
        assert_eq!(
            rewrite("Although the floor looked clean, we checked it again."),
            "We checked it again although the floor looked clean."
        );
        for text in [
            "If you register early, then you can only use the public entrance.",
            "Because the fuse blew, the pump did not run.",
            "If they had enough insulation, the pipes would survive; however, the sensors would still freeze.",
            "The engineers said the fuse ran hot; therefore, the next fuse may also fail.",
        ] {
            assert_eq!(rewrite(text), text);
        }
    }

    #[test]
    fn distinguishes_editable_phrases_from_context_and_draft_framing() {
        let ordinary = "A railway operator may inspect the historic tapestry before the festival. The landscape gets dry in summer.";
        assert!(analyze(ordinary).is_empty());
        let interaction = "Here’s a revised version: we can still revise it tomorrow.";
        let findings = analyze(interaction);
        assert!(findings
            .iter()
            .any(|f| f.code == "draft-wrapper" && f.excerpts == ["Here’s a revised version"]));
        assert_eq!(rewrite(interaction), interaction);
        assert!(analyze("She wrote, ‘As an AI assistant, I can help.’").is_empty());
        let emphatic = "It is imperative to note that the inlet must stay closed.";
        assert!(!analyze(emphatic).is_empty());
        assert_eq!(rewrite(emphatic), emphatic);
    }

    #[test]
    fn splits_independent_clauses_and_retains_the_contrast() {
        assert_eq!(rewrite("The engine ran normally during the first test; however, it lost power on the next run."), "The engine ran normally during the first test. However, it lost power on the next run.");
    }

    #[test]
    fn splits_long_coordinated_clauses_without_inventing_or_losing_a_connective() {
        let original = "The new training guide includes a separate practice task at the end of each chapter, and it gives readers time to apply the main concepts before moving on to the next topic.";
        let drafted = "The new training guide includes a separate practice task at the end of each chapter. And it gives readers time to apply the main concepts before moving on to the next topic.";
        assert_eq!(rewrite(original), drafted);
        assert!(analyze(original)
            .iter()
            .any(|f| f.code == "sentence-structure"));
        let conditional = "If the new training guide includes a separate practice task at the end of each chapter, and it gives readers time to apply the main concepts, the training team can approve it.";
        assert_eq!(rewrite(conditional), conditional);
        assert_eq!(
            rewrite("In addition to this request, we need a new report."),
            "In addition to this request, we need a new report."
        );
    }

    #[test]
    fn splits_academic_clauses_without_moving_citations_numbers_or_qualifiers() {
        let original = "The external study used 4.5 kg in the initial test (Iqbal et al., 2024), so our protocol cannot directly reproduce the reported measurement.";
        let expected = "The external study used 4.5 kg in the initial test (Iqbal et al., 2024). So our protocol cannot directly reproduce the reported measurement.";
        assert_eq!(rewrite(original), expected);
        assert!(similarity(original, expected).protected_details_match);
        let original = "The main cohort contains observations taken at five-minute intervals and retains baseline records from January, which means a shorter recording cannot provide the same comparison.";
        let expected = "The main cohort contains observations taken at five-minute intervals and retains baseline records from January. This means a shorter recording cannot provide the same comparison.";
        assert_eq!(rewrite(original), expected);
    }

    #[test]
    fn turns_semicolon_separated_actions_into_sentences_but_leaves_nested_lists() {
        assert_eq!(
            rewrite("Audit the reference data (Kim, 2019) against the published counts; remove rows with missing timestamps; and evaluate the cleaned results on the independent sample."),
            "Audit the reference data (Kim, 2019) against the published counts. Remove rows with missing timestamps. And evaluate the cleaned results on the independent sample."
        );
        for original in [
            "The evaluation uses three components: a calibrated camera linked to the test network; a reference sensor installed by the engineer; and a duplicate signal recorded for comparison.",
            "The warning applies to the control groups, to all staff who will inspect the sample, and to external teams that will receive only anonymised summaries.",
            "If the sample exceeds 4 kg, the container must remain sealed, so a smaller container cannot be used for calibration.",
            "The guide describes equipment that passes the safety review, and whose underlying wiring is maintained by the onsite engineering team.",
        ] {
            assert_eq!(rewrite(original), original);
        }
    }

    #[test]
    fn splits_after_a_long_subject_aside_without_touching_it_or_its_numbers() {
        let original = "A second measurement, taken across 4,421 carefully validated observations from sites that employ independent methods, found that the error rate rose from 12.1 in 2012 to 17.5 in 2024, so a model trained once does not stay current.";
        let revised = "A second measurement covered 4,421 carefully validated observations from sites that employ independent methods. It found that the error rate rose from 12.1 in 2012 to 17.5 in 2024. So a model trained once does not stay current.";
        assert_eq!(rewrite(original), revised);
        assert!(similarity(original, revised).protected_details_match);
    }

    #[test]
    fn splits_joint_findings_only_with_an_explicit_attribution() {
        let original = "An audit of the main dataset found that the raw address alone separates the groups with a score of 1.0000, and that a tree with three levels reaches 0.9997 (Lee, 2025).";
        let revised = "An audit of the main dataset found that the raw address alone separates the groups with a score of 1.0000. The audit also found that a tree with three levels reaches 0.9997 (Lee, 2025).";
        assert_eq!(rewrite(original), revised);
        assert!(similarity(original, revised).protected_details_match);
        for unsafe_split in [
            "The audit only found that the original model could exceed the other two models under current conditions, and that the baseline does not consistently stay current.",
            "An analysis found that the report claimed that the model performs well using newer records, and that accuracy was attributed to newer observations from three sites.",
        ] {
            assert_eq!(rewrite(unsafe_split), unsafe_split);
        }
    }

    #[test]
    fn flags_uniform_rhythm_and_repeated_openings_without_guessing_authorship() {
        let text = "The team found that the battery was worn out during testing. The team also checked the cables and cleaned the outside casing. The team then sent the updated report to the owner.";
        let codes: Vec<_> = analyze(text)
            .into_iter()
            .map(|finding| finding.code)
            .collect();
        assert!(codes.contains(&"uniform-rhythm"));
        assert!(codes.contains(&"repeated-opening"));
    }

    #[test]
    fn keeps_quotations_urls_references_and_whitespace() {
        let original = "  In order to check “furthermore, we must wait”, see https://example.org/in-order-to [in conclusion] (in order to cite this).  ";
        assert_eq!(rewrite(original), "  To check “furthermore, we must wait”, see https://example.org/in-order-to [in conclusion] (in order to cite this).  ");
        let findings = analyze(original);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].excerpts, ["In order to"]);
        assert_eq!(
            rewrite("Refer to prior-to@example.org and the landscape."),
            "Refer to prior-to@example.org and the landscape."
        );
    }

    #[test]
    fn detects_numeric_qualifier_and_quoted_changes_independently_of_overlap() {
        let original = "The “safe” label says we must not exceed −3.5 kg during the test.";
        let revised = "The “tested” label says we may exceed 3.5 lb during the test.";
        let difference = similarity(original, revised);
        assert!((50..100).contains(&difference.score));
        assert!(!difference.protected_details_match);
        assert_eq!(difference.notes.len(), 3);
        let same_details = similarity("We cannot lift 3.5 kg.", "We can’t lift 3.5 kg.");
        assert_eq!(same_details.score, 100);
        assert!(same_details.protected_details_match);
        assert!(
            !similarity(
                "Box A holds 2 kg; box B holds 4 kg.",
                "Box A holds 4 kg; box B holds 2 kg."
            )
            .protected_details_match
        );
    }

    #[test]
    fn keeps_uncertainty_and_strength_when_no_safe_rule_applies() {
        let source = "It should be noted that thermal exposure may cause damage at 50 °C. Only eligible participants can respond.";
        assert_eq!(rewrite(source), source);
        assert!(!analyze(source).is_empty());
    }

    #[test]
    fn handles_unpunctuated_unicode_without_breaking_utf8() {
        assert_eq!(
            rewrite("In order to help Ana and Chloé  "),
            "To help Ana and Chloé  "
        );
        assert_eq!(rewrite("   It is worth noting that voilà"), "   Voilà");
    }
}
