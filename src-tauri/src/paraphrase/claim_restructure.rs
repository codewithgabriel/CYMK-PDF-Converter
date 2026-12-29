//! Reorder explicit academic claims while retaining their attribution and scope.
use super::{
    academic_statement, boundaries, capitalize, has_scope_risk, lowercase_head,
    protected_details_match, protected_ranges, words,
};

pub(super) fn revise_sentence(sentence: &str) -> Option<String> {
    let body = sentence.strip_suffix('.')?;
    if body.contains(['\n', '\r', '\t', '?', '!']) {
        return None;
    }
    reframe_capability_gap(sentence)
        .or_else(|| front_dataset_context(body))
        .or_else(|| foreground_model_behaviour(body))
        .or_else(|| foreground_open_question(body))
        .filter(|draft| protected_details_match(sentence, draft))
}

fn front_dataset_context(body: &str) -> Option<String> {
    // Move a specific dataset from the reported claim to its opening. A
    // regular noun phrase after "in" could instead be part of the claim.
    let protection = protected_ranges(body);
    let mut candidates = [
        " found that in ",
        " observed that in ",
        " confirmed that in ",
    ]
    .into_iter()
    .flat_map(|separator| {
        boundaries(body, separator, &protection)
            .into_iter()
            .map(move |at| (separator, at))
    });
    let (separator, at) = candidates.next()?;
    if candidates.next().is_some() {
        return None;
    }
    let source = &body[..at];
    const SOURCES: &[&str] = &[
        "analysis",
        "audit",
        "evaluation",
        "experiment",
        "review",
        "study",
        "test",
    ];
    let source_words = words(source);
    if !source_words.first().is_some_and(|word| {
        matches!(
            word.normalized.as_str(),
            "the" | "a" | "an" | "this" | "our"
        )
    }) || !source_words
        .iter()
        .skip(1)
        .take(3)
        .any(|word| SOURCES.contains(&word.normalized.as_str()))
        || has_scope_risk(source)
        || source.contains([',', ':', ';'])
        || source_words.iter().any(|word| {
            matches!(
                word.normalized.as_str(),
                "and" | "or" | "each" | "either" | "merely"
            )
        })
    {
        return None;
    }
    let claim = &body[at + separator.len()..];
    let (dataset, claim) = claim.split_once(' ')?;
    let dataset = dataset.trim_end_matches(',');
    if !dataset.bytes().any(|ch| ch.is_ascii_uppercase())
        || !dataset.bytes().any(|ch| ch.is_ascii_digit())
        || !dataset.contains('-')
        || !dataset
            .bytes()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == b'-')
        || !["the ", "a ", "an ", "each ", "both "]
            .iter()
            .any(|prefix| claim.starts_with(prefix))
        || !academic_statement(claim, &protected_ranges(claim), false)
    {
        return None;
    }
    let attribution = separator.strip_suffix(" in ")?;
    let source = source
        .strip_prefix("Our ")
        .map_or_else(|| lowercase_head(source), |tail| format!("our {tail}"));
    let source = match source.strip_suffix(" conducted for this study") {
        Some(head) => format!("{head} for this study"),
        None => source,
    };
    Some(format!("For {dataset}, {source}{attribution} {claim}."))
}

fn foreground_model_behaviour(body: &str) -> Option<String> {
    // The second clause explicitly refers to the same model via "it".
    // Preserve the action covered by "not" as an independent assertion.
    const SUBJECTS: &[&str] = &[
        "algorithm",
        "classifier",
        "detector",
        "model",
        "procedure",
        "system",
        "test",
    ];
    const ACTIONS: &[&str] = &[
        "checking",
        "counting",
        "detecting",
        "identifying",
        "measuring",
        "memorising",
        "memorizing",
        "predicting",
        "recalling",
        "repeating",
        "tracking",
        "using",
    ];
    let protection = protected_ranges(body);
    let [split] = boundaries(body, "; it is ", &protection)[..] else {
        return None;
    };
    let left = &body[..split];
    let action = &body[split + "; it is ".len()..];
    let [negation] = boundaries(left, " is not ", &protection)[..] else {
        return None;
    };
    let subject = &left[..negation];
    let rejected = &left[negation + " is not ".len()..];
    let tokens = words(subject);
    let [article, noun, ..] = tokens.as_slice() else {
        return None;
    };
    if !matches!(article.normalized.as_str(), "the" | "a" | "this")
        || !SUBJECTS.contains(&noun.normalized.as_str())
        || subject.contains([',', ';', ':', '('])
        || tokens.iter().skip(2).any(|word| {
            matches!(
                word.normalized.as_str(),
                "and" | "or" | "that" | "which" | "who"
            )
        })
        || [action, rejected].into_iter().any(|part| {
            !words(part)
                .first()
                .is_some_and(|word| ACTIONS.contains(&word.normalized.as_str()))
                || !boundaries(part, "; ", &protected_ranges(part)).is_empty()
        })
        || rejected.contains([',', ':'])
        || words(action)
            .iter()
            .skip(1)
            .any(|word| SUBJECTS.contains(&word.normalized.as_str()))
    {
        return None;
    }
    Some(format!(
        "{subject} is {action}. That {} is not {rejected}.",
        noun.normalized
    ))
}

fn foreground_open_question(body: &str) -> Option<String> {
    let protected = protected_ranges(body);
    let [at] = boundaries(body, ", namely whether ", &protected)[..] else {
        return None;
    };
    let frame = body[..at].strip_prefix("A ")?;
    let (kind, status) = frame.split_once(" question ")?;
    let kind = match kind {
        "prior" => "earlier",
        "earlier" | "further" | "remaining" | "separate" => kind,
        _ => return None,
    };
    let status = status
        .strip_prefix("is ")
        .or_else(|| status.strip_prefix("remains "))?;
    let (also, status) = status
        .strip_prefix("also ")
        .map_or(("", status), |status| (" also", status));
    if !matches!(status, "unasked" | "unanswered" | "unresolved") {
        return None;
    }
    let question = &body[at + ", namely whether ".len()..];
    if !(academic_statement(question, &protected_ranges(question), false)
        || words(question).iter().skip(2).take(4).any(|word| {
            matches!(
                word.normalized.as_str(),
                "survive" | "survives" | "retain" | "retains"
            )
        }))
        || question.contains([':', ';'])
    {
        return None;
    }
    Some(format!(
        "The {kind} question of whether {question}{also} remains {status}."
    ))
}

pub(super) fn reframe_capability_gap(sentence: &str) -> Option<String> {
    let body = sentence.strip_suffix('.')?;
    let protection = protected_ranges(body);
    let [split] = boundaries(body, ", but ", &protection)[..] else {
        return None;
    };
    let prior = &body[..split];
    let gap = &body[split + ", but ".len()..];
    let (items, evidence) = prior.split_once(" have each been ")?;
    let evidence = match evidence {
        "demonstrated independently"
        | "shown independently"
        | "demonstrated separately"
        | "shown separately" => evidence,
        _ => return None,
    };
    let (head, purpose) = gap.split_once(" integrates all three ")?;
    if !matches!(
        head,
        "no reviewed study" | "no included study" | "no published study" | "no study in the review"
    ) || !["in one ", "in a single ", "within one "]
        .iter()
        .any(|prefix| purpose.starts_with(prefix))
        || !(3..=6).contains(&words(purpose).len())
        || purpose.contains([',', ';', ':', '('])
    {
        return None;
    }
    let (first, remaining) = items.split_once(", ")?;
    let (second, third) = remaining.split_once(" and ")?;
    let comma = if second.ends_with(',') { "," } else { "" };
    let second = second.trim_end_matches(',');
    if [first, second, third].into_iter().any(|item| {
        !(1..=5).contains(&words(item).len())
            || item.contains([',', ':', ';', '(', ')'])
            || has_scope_risk(item)
            || words(item).iter().any(|word| {
                matches!(
                    word.normalized.as_str(),
                    "and" | "or" | "is" | "are" | "was" | "were" | "has" | "have" | "had"
                )
            })
    }) {
        return None;
    }
    // Moving the list behind the verb changes the sentence case of its first
    // item. Only lower initial capitals that we can identify as common nouns.
    let first_word = words(first).into_iter().next()?;
    let first = if !first.starts_with(char::is_uppercase)
        || first[first_word.range.clone()]
            .chars()
            .skip(1)
            .any(char::is_uppercase)
    {
        first.to_owned()
    } else if [
        "accuracy",
        "adaptability",
        "anonymisation",
        "anonymization",
        "auditing",
        "authentication",
        "detection",
        "encryption",
        "evaluation",
        "explainability",
        "interpretability",
        "monitoring",
        "privacy",
        "robustness",
        "transparency",
    ]
    .contains(&first_word.normalized.as_str())
    {
        format!(
            "{}{}",
            first_word.normalized,
            &first[first_word.range.end..]
        )
    } else {
        return None;
    };
    let draft = format!(
        "{} combines {first}, {second}{comma} and {third} {purpose}. All three have been {evidence}.",
        capitalize(head)
    );
    protected_details_match(sentence, &draft).then_some(draft)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn puts_the_dataset_first_without_dropping_attribution_or_numeric_values() {
        let original = "The validation audit conducted for this study found that in LAB-2024-v2 the two address fields separate classes, and the duration fields reach 0.71 (Li, 2023).";
        assert_eq!(
            revise_sentence(original).as_deref(),
            Some("For LAB-2024-v2, the validation audit for this study found that the two address fields separate classes, and the duration fields reach 0.71 (Li, 2023).")
        );
        assert!(
            revise_sentence("The audit found that in some cases the scores reach 0.71.").is_none()
        );
        assert!(
            revise_sentence("The audit only found that in LAB-2024-v2 the scores reach 0.71.")
                .is_none()
        );
        assert_eq!(
            revise_sentence("Our analysis observed that in LAB-2024-v2 the two address fields separate classes.").as_deref(),
            Some("For LAB-2024-v2, our analysis observed that the two address fields separate classes.")
        );
    }

    #[test]
    fn leads_with_the_observed_action_while_preserving_the_negative_claim() {
        let original = "A model trained on these records is not learning the usual pattern; it is recalling the group identifier, which transfers to no other trial.";
        // The rejected action must be a verb explicitly modelled by the rule.
        assert_eq!(revise_sentence(original), None);
        let original = original.replace("learning", "detecting");
        assert_eq!(
            revise_sentence(&original).as_deref(),
            Some("A model trained on these records is recalling the group identifier, which transfers to no other trial. That model is not detecting the usual pattern.")
        );
        assert!(revise_sentence(
            "A model is not detecting errors; it is identifying cases another model missed."
        )
        .is_none());
    }

    #[test]
    fn puts_the_question_before_its_status() {
        assert_eq!(
            revise_sentence("A prior question is also unasked, namely whether the published results survive retesting.").as_deref(),
            Some("The earlier question of whether the published results survive retesting also remains unasked.")
        );
        assert!(revise_sentence(
            "A prior question is also unasked, namely whether the published results."
        )
        .is_none());
    }

    #[test]
    fn puts_the_gap_first_and_keeps_each_of_the_three_items() {
        let text = "Authentication, user monitoring, and network filtering have each been demonstrated independently, but no included study integrates all three in a single system.";
        assert_eq!(
            reframe_capability_gap(text).as_deref(),
            Some("No included study combines authentication, user monitoring, and network filtering in a single system. All three have been demonstrated independently.")
        );
        assert!(reframe_capability_gap("Authentication, logging, monitoring, and filtering have each been demonstrated independently, but no included study integrates all three in a single system.").is_none());
        assert!(reframe_capability_gap("Authentication, logging, and filtering have each been demonstrated in multiple trials, but no included study integrates all three in a single system.").is_none());
    }
}
