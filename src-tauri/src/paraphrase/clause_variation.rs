//! Change the placement of explicit relationships between whole clauses.
use super::{
    academic_statement, boundaries, capitalize, explicit_subject, lowercase_head, protected_ranges,
    words,
};
use std::ops::Range;

pub(super) fn revise_sentence(sentence: &str) -> Option<String> {
    let body = sentence.strip_suffix('.')?;
    if body.contains(['\n', '\r', '\t', '?', '!']) || !body.starts_with(char::is_alphabetic) {
        return None;
    }
    let protected = protected_ranges(body);
    if !boundaries(body, ": ", &protected).is_empty() {
        return None;
    }
    split_coordination(body, &protected)
        .or_else(|| front_reason(body, &protected))
        .or_else(|| unpack_appraisal(body))
}

fn split_coordination(body: &str, protected: &[Range<usize>]) -> Option<String> {
    let separators = [
        (", but ", "But "),
        (", yet ", "Yet "),
        (", whereas ", "By contrast, "),
        (", though ", "Even so, "),
        (", which is why ", "That is why "),
        (", which means ", "This means "),
        (", so ", "So "),
        (", and ", "And "),
        ("; ", ""),
    ];
    let mut cuts = separators.into_iter().flat_map(|(separator, transition)| {
        boundaries(body, separator, protected)
            .into_iter()
            .map(move |index| (index, separator, transition))
    });
    let (index, separator, transition) = cuts.next()?;
    // Multiple visible clauses can have shared conditions or an attribution.
    // Keep these sentences as a single unit unless another rule knows the scope.
    if cuts.next().is_some() {
        return None;
    }
    let (left, right) = (&body[..index], &body[index + separator.len()..]);
    if !boundaries(left, ", which ", &protected_ranges(left)).is_empty() {
        // A following coordination can be inside the nonrestrictive clause.
        return None;
    }
    if words(body).len() < 12
        || !has_unshared_scope(left)
        || !is_statement(left)
        || !is_statement(right)
        || (separator == ", and "
            && (!explicit_subject(right)
                || ["the reason ", "the way ", "the fact "]
                    .iter()
                    .any(|opening| right.starts_with(opening))))
    {
        return None;
    }
    let tail = if transition.is_empty() {
        capitalize(right)
    } else {
        format!("{transition}{right}")
    };
    Some(format!("{left}. {tail}."))
}

fn front_reason(body: &str, protected: &[Range<usize>]) -> Option<String> {
    let mut cuts = [
        (", because ", "Because"),
        (", since ", "Since"),
        (" because ", "Because"),
    ]
    .into_iter()
    .flat_map(|(separator, marker)| {
        boundaries(body, separator, protected)
            .into_iter()
            .filter(move |&index| !separator.starts_with(' ') || !body[..index].ends_with(','))
            .map(move |index| (index, separator, marker))
    });
    let (index, separator, marker) = cuts.next()?;
    if cuts.next().is_some() {
        return None;
    }
    let (claim, reason) = (&body[..index], &body[index + separator.len()..]);
    let lower = lowercase_head(claim);
    if lower == claim
        || !has_unshared_scope(claim)
        || !is_statement(claim)
        || !is_statement(reason)
        || words(reason).iter().any(|word| {
            matches!(
                word.normalized.as_str(),
                "it" | "its"
                    | "they"
                    | "them"
                    | "their"
                    | "one"
                    | "ones"
                    | "this"
                    | "these"
                    | "those"
                    | "such"
                    | "so"
            )
        })
        || [claim, reason].into_iter().any(|clause| {
            let protection = protected_ranges(clause);
            !boundaries(clause, ", ", &protection).is_empty()
                || !boundaries(clause, "; ", &protection).is_empty()
        })
        || (separator == " because "
            && words(claim).iter().any(|word| {
                matches!(
                    word.normalized.as_str(),
                    "not" | "never" | "only" | "just" | "no" | "first" | "even" | "rather"
                ) || word.normalized.ends_with("n't")
            }))
    {
        return None;
    }
    // Unlike "since February", this is a full finite clause after a comma.
    // Copy the reason intact. The shared numeric-order and literal guards
    // reject any candidate that moves protected details past one another.
    Some(format!("{marker} {reason}, {lower}."))
}

fn unpack_appraisal(body: &str) -> Option<String> {
    let (appraisal, claim) = body.split_once(" is that ")?;
    if ![
        "The weakness",
        "The difficulty",
        "The problem",
        "The advantage",
    ]
    .contains(&appraisal)
        || !explicit_subject(claim)
        || !is_statement(claim)
        || claim.contains([',', ';', ':'])
    {
        return None;
    }
    Some(format!(
        "{}. That is {}.",
        capitalize(claim),
        lowercase_head(appraisal)
    ))
}

fn is_statement(clause: &str) -> bool {
    let protected = protected_ranges(clause);
    if academic_statement(clause, &protected, true) {
        return true;
    }
    // Common academic predicates missing from the shared recognizer. Match
    // only unambiguous third-person forms after an explicit subject.
    explicit_subject(clause)
        && !clause.starts_with("that ")
        && words(clause)
            .iter()
            .filter(|word| !super::overlaps(&protected, &word.range))
            .skip(1)
            .take(6)
            .take_while(|word| {
                !matches!(
                    word.normalized.as_str(),
                    "that" | "which" | "who" | "whose" | "when" | "what" | "if" | "to"
                )
            })
            .any(|word| {
                matches!(
                    word.normalized.as_str(),
                    "rests"
                        | "matters"
                        | "needs"
                        | "excludes"
                        | "addresses"
                        | "reflects"
                        | "biases"
                )
            })
}

fn has_unshared_scope(clause: &str) -> bool {
    let protected = protected_ranges(clause);
    let tokens = words(clause);
    let tokens: Vec<_> = tokens
        .iter()
        .filter(|word| !super::overlaps(&protected, &word.range))
        .map(|word| word.normalized.as_str())
        .collect();
    !tokens.iter().any(|&word| {
        matches!(
            word,
            "if" | "unless"
                | "while"
                | "whilst"
                | "though"
                | "whereas"
                | "since"
                | "when"
                | "whenever"
                | "until"
                | "where"
                | "whether"
                | "either"
                | "provided"
                | "because"
                | "although"
        )
    }) && !tokens.windows(2).any(|pair| {
        pair == ["not", "only"]
            || (pair[1] == "that"
                && matches!(
                    pair[0],
                    "argue"
                        | "argues"
                        | "argued"
                        | "assume"
                        | "assumes"
                        | "assumed"
                        | "believe"
                        | "believes"
                        | "believed"
                        | "claim"
                        | "claims"
                        | "claimed"
                        | "conclude"
                        | "concludes"
                        | "concluded"
                        | "establish"
                        | "establishes"
                        | "established"
                        | "expect"
                        | "expects"
                        | "expected"
                        | "find"
                        | "finds"
                        | "found"
                        | "note"
                        | "notes"
                        | "noted"
                        | "observe"
                        | "observes"
                        | "observed"
                        | "report"
                        | "reports"
                        | "reported"
                        | "say"
                        | "says"
                        | "said"
                        | "show"
                        | "shows"
                        | "showed"
                        | "suggest"
                        | "suggests"
                        | "suggested"
                ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn varies_shorter_independent_clauses_and_preserves_the_relationship() {
        let source =
            "The review includes all 53 records, but the test excludes the 8 cancelled orders.";
        assert_eq!(
            revise_sentence(source).as_deref(),
            Some(
                "The review includes all 53 records. But the test excludes the 8 cancelled orders."
            )
        );
        let source =
            "The archive holds seven separate records (Nash, 2010), which is why the team needs more time.";
        assert_eq!(
            revise_sentence(source).as_deref(),
            Some("The archive holds seven separate records (Nash, 2010). That is why the team needs more time.")
        );
    }

    #[test]
    fn fronts_explicit_cause_and_moves_the_appraisal_to_its_own_sentence() {
        assert_eq!(
            revise_sentence("This constraint matters in practice, because the older tool cannot read the new records.").as_deref(),
            Some("Because the older tool cannot read the new records, this constraint matters in practice.")
        );
        assert_eq!(
            revise_sentence("The weakness is that the work is diagnostic only.").as_deref(),
            Some("The work is diagnostic only. That is the weakness.")
        );
    }

    #[test]
    fn leaves_embedded_attribution_and_unclear_negation_intact() {
        for source in [
            "The report found that the drain fails early, but the crews have a spare.",
            "The review established that the rates stay low, and the uncertainty remains unusually high.",
            "The study needs an instrument that checks data, and that addresses the problem of gaps.",
            "This is the reason the tool reads the data, and the reason the team compares the results.",
            "The team does not approve the change because the speakers offer different explanations.",
            "The network needs a monitoring layer, because without it the operators might miss outages.",
            "The firm cannot certify the old equipment, because the data needed to do so is missing.",
            "The lab will remain remote, since no institute has agreed to host one and it already serves two regions.",
            "The review includes all items, but not the ones hidden in the filing cabinet.",
            "The archive has many files, and it indexes them, yet the old lists remain.",
            "The author calls the review useful, because she notes that older reports agree, too.",
        ] {
            assert_eq!(revise_sentence(source), None, "{source}");
        }
    }
}
