//! Separate reported totals, subsets and equivalent rates without recalculating them.
use super::{academic_statement, boundaries, protected_ranges, words};

pub(super) fn revise_sentence(sentence: &str) -> Option<String> {
    let body = sentence.strip_suffix('.')?;
    split_subset(body)
        .or_else(|| split_rate_equivalence(body))
        .or_else(|| foreground_design(body))
}

fn split_subset(body: &str) -> Option<String> {
    let protected = protected_ranges(body);
    let [at] = boundaries(body, ", of which ", &protected)[..] else {
        return None;
    };
    let (total_clause, subset) = (&body[..at], &body[at + ", of which ".len()..]);
    if total_clause.contains([';', ':', '\r', '\n'])
        || !academic_statement(total_clause, &protected_ranges(total_clause), false)
    {
        return None;
    }
    let (count, predicate) = subset.split_once(' ')?;
    let (verb, object) = predicate.split_once(' ')?;
    if !is_count(count)
        || ![
            "carry",
            "contained",
            "contain",
            "include",
            "included",
            "listed",
            "list",
            "record",
            "recorded",
            "show",
            "showed",
            "reported",
            "report",
        ]
        .contains(&verb)
        || !plain_phrase(object)
    {
        return None;
    }
    let (lead, total) = [" produced ", " yielded ", " identified ", " returned "]
        .into_iter()
        .find_map(|verb| {
            let [pos] = boundaries(total_clause, verb, &protected)[..] else {
                return None;
            };
            Some((&total_clause[..pos], &total_clause[pos + verb.len()..]))
        })?;
    let (quantity, unit) = total.split_once(' ')?;
    if lead.contains(';')
        || lead.match_indices(',').any(|(pos, _)| {
            !(pos > 0
                && lead.as_bytes()[pos - 1].is_ascii_digit()
                && lead.as_bytes().get(pos + 1).is_some_and(u8::is_ascii_digit))
        })
        || super::has_clear_finite_verb(lead)
        || super::has_scope_risk(lead)
        || !super::meaning_markers(&super::expanded_tokens(lead)).is_empty()
        || words(lead).iter().any(|word| {
            ["found", "showed", "observed", "confirmed", "suggested"]
                .contains(&word.normalized.as_str())
        })
        || !is_count(quantity)
        || !plain_phrase(unit)
        || !words(unit).last().is_some_and(|word| {
            [
                "entries",
                "events",
                "files",
                "observations",
                "records",
                "samples",
                "transactions",
            ]
            .contains(&word.normalized.as_str())
        })
    {
        return None;
    }
    Some(format!("{total_clause}. Of those {unit}, {subset}."))
}

fn split_rate_equivalence(body: &str) -> Option<String> {
    let (rate, ratio) = body.strip_prefix("That is ")?.split_once(", one ")?;
    let (name, value) = rate.split_once(" of ")?;
    let value = value
        .strip_suffix(" per cent")
        .or_else(|| value.strip_suffix('%'))?;
    let (unit, denominator) = ratio.rsplit_once(" in ")?;
    if ![
        "a positive rate",
        "a negative rate",
        "an error rate",
        "a failure rate",
        "a response rate",
    ]
    .contains(&name)
        || !value.split('.').all(is_count)
        || value.matches('.').count() > 1
        || !plain_phrase(unit)
        || !is_count(denominator)
    {
        return None;
    }
    Some(format!(
        "That is {rate}. In other words, that is one {ratio}."
    ))
}

fn is_count(value: &str) -> bool {
    let mut groups = value.split(',');
    let Some(first) = groups.next() else {
        return false;
    };
    !first.is_empty()
        && first.bytes().all(|byte| byte.is_ascii_digit())
        && (!value.contains(',') || first.len() <= 3)
        && groups.all(|group| group.len() == 3 && group.bytes().all(|byte| byte.is_ascii_digit()))
}

pub(super) fn split_count_and_window(sentence: &str) -> Option<String> {
    let body = sentence.strip_suffix('.')?;
    let protection = protected_ranges(body);
    let [consequence_at] = boundaries(body, ", which means ", &protection)[..] else {
        return None;
    };
    let (joint, consequence) = (
        &body[..consequence_at],
        &body[consequence_at + ", which means ".len()..],
    );
    let (count, belonging) = joint.strip_prefix("Those ")?.split_once(" belong to ")?;
    let (members, window) = belonging.split_once(" and fall entirely within ")?;
    let (member_count, member_type) = members.strip_prefix("only ")?.split_once(' ')?;
    let (first_day, end) = window.strip_prefix("days ")?.split_once(" to ")?;
    let (last_day, period) = end.split_once(" of the ")?;
    let (total_days, series) = period.split_once("-day ")?;
    if ![count, member_count, first_day, last_day, total_days]
        .into_iter()
        .all(is_count)
        || !["distinct users", "distinct accounts", "distinct subjects"].contains(&member_type)
        || !["capture", "trial", "study", "observation period"].contains(&series)
        || !super::explicit_subject(consequence)
        || !academic_statement(consequence, &protected_ranges(consequence), true)
        || consequence.contains([',', ';', ':'])
    {
        return None;
    }
    let consequence = if let Some(split) =
        consequence.strip_suffix(" leaves the test partition with nothing to detect")
    {
        format!("So under {split}, the test partition has nothing to detect")
    } else {
        format!("That means {}", super::lowercase_head(consequence))
    };
    Some(format!(
        "Those {count} belong to {members}. That subset falls entirely within {window}. {consequence}."
    ))
}

pub(super) fn clarify_design_properties(sentence: &str, context: &str) -> Option<String> {
    if sentence != "Both properties shape the evaluation design reported here." {
        return None;
    }
    let ranges = super::sentence_ranges(context, &protected_ranges(context));
    let (last, earlier) = ranges.split_last()?;
    let previous = &context[last.clone()];
    let (count, _) = previous.strip_prefix("Those ")?.split_once(" belong to ")?;
    if !previous.contains(" distinct users and fall entirely within ")
        || !previous.contains("-day capture, which means ")
        || split_count_and_window(previous).is_none()
        || !earlier.iter().rev().take(2).any(|range| {
            let sentence = &context[range.clone()];
            sentence.contains(&format!(" user-day records, of which {count} "))
                && sentence.strip_suffix('.').and_then(split_subset).is_some()
        })
    {
        return None;
    }
    Some(
        "The evaluation design accounts for how many users these records involve and when they appear in the capture."
            .into(),
    )
}

fn foreground_design(body: &str) -> Option<String> {
    let (factors, design) = body.split_once(" shape ")?;
    let factors = factors.strip_prefix("Both ")?;
    if !["constraints", "factors", "findings", "properties"].contains(&factors)
        || ![
            "the evaluation design",
            "the evaluation design reported here",
            "the experimental design",
            "the study design",
        ]
        .contains(&design)
    {
        return None;
    }
    if design == "the evaluation design reported here" {
        return Some(format!(
            "Both {factors} shape the evaluation design described here."
        ));
    }
    Some(format!(
        "{} is shaped by both {factors}.",
        super::capitalize(design)
    ))
}

fn plain_phrase(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|ch| ch.is_alphabetic() || matches!(ch, ' ' | '-'))
        && !words(value).iter().any(|word| {
            [
                "and", "or", "that", "which", "if", "when", "were", "are", "is", "was", "have",
                "had", "of", "in", "for", "only", "not",
            ]
            .contains(&word.normalized.as_str())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_numeric_subsets_and_rate_equivalents_without_moving_values() {
        for (source, draft) in [
            (
                "A full pass over the 433,020 measurements produced 28,401 day-level records, of which 108 show sensor faults.",
                "A full pass over the 433,020 measurements produced 28,401 day-level records. Of those day-level records, 108 show sensor faults.",
            ),
            (
                "That is a failure rate of 0.0625 per cent, one broken component in 1,600.",
                "That is a failure rate of 0.0625 per cent. In other words, that is one broken component in 1,600.",
            ),
            (
                "Both constraints shape the experimental design.",
                "The experimental design is shaped by both constraints.",
            ),
            (
                "Both findings shape the evaluation design reported here.",
                "Both findings shape the evaluation design described here.",
            ),
        ] {
            assert_eq!(revise_sentence(source).as_deref(), Some(draft));
            assert!(super::super::protected_details_match(source, draft));
        }
    }

    #[test]
    fn isolates_the_membership_count_observation_window_and_consequence() {
        let source = "Those 28 belong to only 11 distinct accounts and fall entirely within days 2 to 9 of the 40-day trial, which means a random split leaves relevant records out.";
        let draft = "Those 28 belong to only 11 distinct accounts. That subset falls entirely within days 2 to 9 of the 40-day trial. That means a random split leaves relevant records out.";
        assert_eq!(split_count_and_window(source).as_deref(), Some(draft));
        assert!(super::super::protected_details_match(source, draft));
        assert_eq!(super::super::review_sentences(source, true).0, draft);
    }

    #[test]
    fn names_the_design_properties_only_with_an_explicit_record_subset() {
        let design = "Both properties shape the evaluation design reported here.";
        let count_and_window = "Those 28 belong to only 11 distinct users and fall entirely within days 2 to 9 of the 40-day capture, which means a random split leaves relevant records out.";
        let earlier = "The audit produced 400 user-day records, of which 28 show anomalies.";
        let context = format!("{earlier} {count_and_window} ");
        assert_eq!(
            clarify_design_properties(design, &context).as_deref(),
            Some("The evaluation design accounts for how many users these records involve and when they appear in the capture.")
        );
        assert!(clarify_design_properties(design, count_and_window).is_none());
        assert!(clarify_design_properties(
            design,
            &format!("The audit produced 400 user-day records, of which 29 show anomalies. {count_and_window}"),
        )
        .is_none());
        assert!(
            clarify_design_properties(design, &format!("{earlier} Those 28 contain errors."))
                .is_none()
        );
        let input = format!("{context}{design}");
        let (draft, _, _) = super::super::review_sentences(&input, true);
        assert!(draft.ends_with(
            "The evaluation design accounts for how many users these records involve and when they appear in the capture."
        ));
        assert!(super::super::protected_details_match(&input, &draft));
    }

    #[test]
    fn leaves_nested_or_ambiguous_counts_untouched() {
        for source in [
            "The audit might have produced 200 records, of which 20 show anomalies.",
            "The researchers found the audit produced 200 records, of which 20 show anomalies.",
            "The audit produced 200 files and 50 records, of which 20 show anomalies.",
            "The audit produced 200 records, of which 1 shows anomalies.",
            "That is a failure rate of 0.0625 per cent, one broken component in the morning.",
        ] {
            assert_eq!(revise_sentence(source), None, "{source}");
        }
        for source in [
            "Those 28 belong to 11 distinct accounts and fall entirely within days 2 to 9 of the 40-day trial, which means a random split leaves relevant records out.",
            "Those 28 belong to only 11 distinct accounts and fall entirely within days 2 to 9 of the 40-day trial, which means excluding the relevant records.",
        ] {
            assert_eq!(split_count_and_window(source), None, "{source}");
        }
    }
}
