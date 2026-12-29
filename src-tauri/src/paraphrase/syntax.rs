//! Local clause-boundary rules for technical prose.
//!
//! Split at an explicit connective only when both halves have a plausible
//! subject and predicate. The wording inside each clause is kept intact.
use super::{academic_statement, boundaries, overlaps, protected_ranges, words};

const SUBJECT_START: &[&str] = &[
    "a", "an", "the", "this", "these", "those", "that", "each", "every", "both", "no", "neither",
    "all", "some", "several", "many", "another", "its", "their", "our", "my", "your", "his", "her",
    "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
];
const PRONOUNS: &[&str] = &["i", "we", "you", "he", "she", "it", "they"];
const AUXILIARIES: &[&str] = &[
    "am",
    "is",
    "are",
    "was",
    "were",
    "has",
    "have",
    "had",
    "can",
    "cannot",
    "could",
    "may",
    "might",
    "must",
    "shall",
    "should",
    "will",
    "would",
    "does",
    "do",
    "did",
    "isn't",
    "aren't",
    "wasn't",
    "weren't",
    "hasn't",
    "haven't",
    "hadn't",
    "can't",
    "couldn't",
    "won't",
    "wouldn't",
    "shouldn't",
    "don't",
    "doesn't",
    "didn't",
];
// A deliberately limited predicate vocabulary. Guessing from an -ed or -s
// ending alone can confuse an adjective or a plural noun with a verb.
const VERBS: &[&str] = &[
    "affect",
    "affects",
    "affected",
    "appear",
    "appears",
    "appeared",
    "apply",
    "applies",
    "applied",
    "arise",
    "arises",
    "arose",
    "begin",
    "begins",
    "began",
    "belong",
    "belongs",
    "belonged",
    "build",
    "builds",
    "built",
    "capture",
    "captures",
    "captured",
    "change",
    "changes",
    "changed",
    "compare",
    "compares",
    "compared",
    "confirm",
    "confirms",
    "confirmed",
    "contain",
    "contains",
    "contained",
    "cost",
    "costs",
    "cover",
    "covers",
    "covered",
    "decay",
    "decays",
    "decayed",
    "decline",
    "declines",
    "declined",
    "depend",
    "depends",
    "depended",
    "describe",
    "describes",
    "described",
    "detect",
    "detects",
    "detected",
    "determine",
    "determines",
    "determined",
    "differ",
    "differs",
    "differed",
    "distinguish",
    "distinguishes",
    "distinguished",
    "exist",
    "exists",
    "existed",
    "explain",
    "explains",
    "explained",
    "fail",
    "fails",
    "failed",
    "fall",
    "falls",
    "fell",
    "follow",
    "follows",
    "followed",
    "force",
    "forces",
    "forced",
    "function",
    "functions",
    "functioned",
    "gain",
    "gains",
    "gained",
    "generate",
    "generates",
    "generated",
    "give",
    "gives",
    "gave",
    "hold",
    "holds",
    "held",
    "identify",
    "identifies",
    "identified",
    "improve",
    "improves",
    "improved",
    "include",
    "includes",
    "included",
    "increase",
    "increases",
    "increased",
    "keep",
    "keeps",
    "kept",
    "lead",
    "leads",
    "led",
    "leave",
    "leaves",
    "left",
    "lose",
    "loses",
    "lost",
    "make",
    "makes",
    "made",
    "match",
    "matches",
    "matched",
    "matter",
    "matters",
    "mattered",
    "measure",
    "measures",
    "measured",
    "need",
    "needs",
    "needed",
    "pass",
    "passes",
    "passed",
    "perform",
    "performs",
    "performed",
    "place",
    "places",
    "placed",
    "predict",
    "predicts",
    "predicted",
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
    "reflect",
    "reflects",
    "reflected",
    "remain",
    "remains",
    "remained",
    "remove",
    "removes",
    "removed",
    "repeat",
    "repeats",
    "repeated",
    "require",
    "requires",
    "required",
    "retain",
    "retains",
    "retained",
    "return",
    "returns",
    "returned",
    "reveal",
    "reveals",
    "revealed",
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
    "sit",
    "sits",
    "sat",
    "sort",
    "sorts",
    "sorted",
    "split",
    "splits",
    "stop",
    "stops",
    "stopped",
    "support",
    "supports",
    "supported",
    "take",
    "takes",
    "took",
    "test",
    "tests",
    "tested",
    "track",
    "tracks",
    "tracked",
    "use",
    "uses",
    "used",
    "vary",
    "varies",
    "varied",
    "work",
    "works",
    "worked",
    "yield",
    "yields",
    "yielded",
];

fn has_matrix_clause(clause: &str, allow_named_subject: bool) -> bool {
    let protected = protected_ranges(clause);
    let tokens = words(clause);
    let mut visible = tokens
        .iter()
        .filter(|word| !overlaps(&protected, &word.range));
    let Some(head) = visible.next() else {
        return false;
    };
    let explicit = SUBJECT_START.contains(&head.normalized.as_str());
    let pronoun = PRONOUNS.contains(&head.normalized.as_str());
    let named = allow_named_subject
        && clause[head.range.clone()].starts_with(char::is_uppercase)
        && !matches!(
            head.normalized.as_str(),
            "after"
                | "although"
                | "as"
                | "because"
                | "before"
                | "by"
                | "if"
                | "in"
                | "once"
                | "since"
                | "under"
                | "unless"
                | "when"
                | "where"
                | "while"
                | "with"
                | "for"
        );
    if !explicit && !pronoun && !named {
        return false;
    }
    let mut previous = head;
    for (i, word) in visible.take(14).enumerate() {
        let value = word.normalized.as_str();
        let gap = &clause[previous.range.end..word.range.start];
        if matches!(
            value,
            "that"
                | "which"
                | "who"
                | "whom"
                | "whose"
                | "if"
                | "unless"
                | "because"
                | "then"
                | "when"
                | "where"
                | "while"
                | "although"
                | "to"
                | "by"
                | "using"
        ) || gap.contains([';', ':'])
        {
            // No matrix verb appeared before a dependent clause or a list.
            return false;
        }
        let next = tokens
            .iter()
            .find(|next| next.range.start > word.range.start);
        if (i > 0 || pronoun || named)
            && (AUXILIARIES.contains(&value) || VERBS.contains(&value))
            && (pronoun || !gap.contains(','))
            && next.is_none_or(|next| {
                // Reject reduced relatives such as "the claims recorded in
                // the ledger". Those words don't make a complete sentence.
                AUXILIARIES.contains(&value)
                    || !matches!(
                        next.normalized.as_str(),
                        "by" | "against" | "during" | "under"
                    )
            })
        {
            return true;
        }
        if pronoun && i > 2 {
            return false;
        }
        previous = word;
    }
    false
}

fn ambiguous_left_scope(clause: &str) -> bool {
    let protection = protected_ranges(clause);
    let tokens: Vec<_> = words(clause)
        .into_iter()
        .filter(|word| !overlaps(&protection, &word.range))
        .collect();
    tokens.iter().any(|word| {
        matches!(
            word.normalized.as_str(),
            "if" | "unless"
                | "when"
                | "where"
                | "whether"
                | "either"
                | "whenever"
                | "provided"
                | "because"
                | "although"
                | "until"
                | "should"
                | "except"
        )
    }) || tokens.windows(2).any(|pair| {
        let first = &pair[0].normalized;
        let second = &pair[1].normalized;
        (second == "that"
            && matches!(
                first.as_str(),
                "say"
                    | "says"
                    | "said"
                    | "argue"
                    | "argues"
                    | "argued"
                    | "claim"
                    | "claims"
                    | "claimed"
                    | "believe"
                    | "believes"
                    | "believed"
                    | "suggest"
                    | "suggests"
                    | "suggested"
                    | "find"
                    | "finds"
                    | "found"
                    | "show"
                    | "shows"
                    | "showed"
                    | "report"
                    | "reports"
                    | "reported"
                    | "observe"
                    | "observes"
                    | "observed"
                    | "conclude"
                    | "concludes"
                    | "concluded"
                    | "indicate"
                    | "indicates"
                    | "indicated"
                    | "expect"
                    | "expects"
                    | "expected"
                    | "predict"
                    | "predicts"
                    | "predicted"
                    | "imagine"
                    | "imagines"
                    | "imagined"
                    | "assume"
                    | "assumes"
                    | "assumed"
                    | "establish"
                    | "establishes"
                    | "established"
                    | "demonstrate"
                    | "demonstrates"
                    | "demonstrated"
                    | "note"
                    | "notes"
                    | "noted"
                    | "admit"
                    | "admits"
                    | "admitted"
                    | "agree"
                    | "agrees"
                    | "agreed"
                    | "prove"
                    | "proves"
                    | "proved"
            ))
            || (first == "not" && second == "only")
    })
}

pub(super) fn revise_sentence(sentence: &str) -> Option<String> {
    let body = sentence.strip_suffix('.')?;
    let protected = protected_ranges(body);
    // Nested lists and dialogue can have their own comma and conjunction
    // syntax. This pass only handles prose outside protected ranges.
    if words(body).len() < 17
        || body.contains(['\r', '\n', '\t', '?', '!'])
        || !boundaries(body, ": ", &protected).is_empty()
        || !boundaries(body, "; ", &protected).is_empty()
    {
        return None;
    }
    for (separator, connector) in [
        (", which is why ", "That is why"),
        (", because ", "This is because"),
        (", though ", "But"),
        (", and ", "And"),
    ] {
        let positions = boundaries(body, separator, &protected);
        let [at] = positions.as_slice() else { continue };
        let left = &body[..*at];
        let right = &body[*at + separator.len()..];
        if words(left).len() < 8
            || words(right).len() < 4
            || ambiguous_left_scope(left)
            || !academic_statement(left, &protected_ranges(left), false)
            || !has_matrix_clause(right, true)
        {
            continue;
        }
        if left.chars().last().is_some_and(char::is_whitespace) {
            continue;
        }
        return Some(format!("{left}. {connector} {right}."));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_long_explicit_coordination() {
        let sentence = "The reference dataset includes traffic collected from three sources (Ng, 2024), and the audit identifies a mismatch in two published totals.";
        assert_eq!(revise_sentence(sentence).as_deref(), Some("The reference dataset includes traffic collected from three sources (Ng, 2024). And the audit identifies a mismatch in two published totals."));
    }

    #[test]
    fn separates_the_reason_without_dropping_it() {
        let sentence = "The system shows no change in the amount of traffic, because the user is working within the permissions already granted.";
        assert_eq!(revise_sentence(sentence).as_deref(), Some("The system shows no change in the amount of traffic. This is because the user is working within the permissions already granted."));
    }

    #[test]
    fn leaves_nested_reasons_and_reduced_relative_fragments_alone() {
        for sentence in [
            "The authors said that the system would flag errors during testing, and the study appears to support that conclusion.",
            "The model not only retains selected values from the first test, and the values recorded in the second test remain too.",
            "The tool reviews the source data during the test, and the samples retained under special conditions.",
            "The model collects event histories for the evaluation of operational alerts, and the measures that describe changes in precision.",
            "The model has been in operation during summer and winter, since the team approved it last week.",
        ] {
            assert!(revise_sentence(sentence).is_none(), "{sentence}");
        }
    }
}
