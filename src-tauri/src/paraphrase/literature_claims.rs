//! Reframe literature claims while keeping evidence and qualifications attached.
use super::{
    academic_statement, boundaries, capitalize, has_scope_risk, protected_details_match,
    protected_ranges, words,
};

pub(super) fn revise_sentence(sentence: &str) -> Option<String> {
    let body = sentence.strip_suffix('.')?;
    if body.chars().any(char::is_control) {
        return None;
    }
    let protected = protected_ranges(body);
    early_method(body, &protected)
        .or_else(|| later_method(body, &protected))
        .or_else(|| sector_specific_reason(body))
        .or_else(|| audit_context(body, &protected))
        .or_else(|| legal_arrangement(body, &protected))
        .or_else(|| research_focus(body, &protected))
        .filter(|draft| protected_details_match(sentence, draft))
}

fn early_method(body: &str, protected: &[std::ops::Range<usize>]) -> Option<String> {
    let [first, second] = boundaries(body, ", ", protected)[..] else {
        return None;
    };
    let subject = &body[..first];
    method_head(subject)?;
    let (example, predicate) = (
        body[first + 2..second].strip_prefix("principally ")?,
        &body[second + 2..],
    );
    let evaluation =
        predicate.strip_prefix("were applied first and remain the strongest performers on ")?;
    if !plain_phrase(example, 6) || evaluation.trim().is_empty() || evaluation.contains([':', ';'])
    {
        return None;
    }
    Some(format!(
        "The earliest work used {}, mainly {example}, and these methods still perform best on {evaluation}.",
        plain_method_subject(subject)?
    ))
}

fn later_method(body: &str, protected: &[std::ops::Range<usize>]) -> Option<String> {
    const JOIN: &str = " followed, on the argument that they ";
    let [at] = boundaries(body, JOIN, protected)[..] else {
        return None;
    };
    let subject = &body[..at];
    method_head(subject)?;
    let rationale = &body[at + JOIN.len()..];
    if words(rationale).len() < 4 || rationale.contains([':', ';']) {
        return None;
    }
    Some(format!(
        "{subject} came next. The argument for using them was that they {rationale}."
    ))
}

fn sector_specific_reason(body: &str) -> Option<String> {
    let (subject, sector) =
        body.split_once(" have since been pursued, each for a reason specific to ")?;
    let (count, subject) = subject.split_once(' ')?;
    if !["Two", "Three", "Four", "Five"].contains(&count)
        || ![
            "further capabilities",
            "additional capabilities",
            "additional approaches",
            "further approaches",
        ]
        .contains(&subject)
        || !["this sector", "this field", "this setting", "this domain"].contains(&sector)
    {
        return None;
    }
    Some(format!("{count} {subject} have since been pursued. Each was pursued for a reason specific to {sector}."))
}

fn research_focus(body: &str, protected: &[std::ops::Range<usize>]) -> Option<String> {
    let [at] = boundaries(body, " examines how ", protected)[..] else {
        return None;
    };
    let (field, subject) = (&body[..at], &body[at + " examines how ".len()..]);
    let [citation] = protected else {
        return None;
    };
    if citation.start <= at
        || citation.end != body.len()
        || !body[citation.clone()].starts_with('(')
    {
        return None;
    }
    let proposition = subject.strip_suffix(&body[citation.clone()])?.trim_end();
    let (object, operations) = proposition.split_once(" are ")?;
    let (action, protection) = match operations {
        "evaded and hardened" => ("evade", "harden"),
        "bypassed and secured" => ("bypass", "secure"),
        _ => return None,
    };
    if !["detectors", "classifiers", "models", "systems"].contains(&object)
        || !plain_phrase(field, 6)
    {
        return None;
    }
    Some(format!(
        "{field} studies ways to {action} {object} and ways to {protection} them {}.",
        &body[citation.clone()]
    ))
}

fn method_head(subject: &str) -> Option<&str> {
    let head = subject.split_whitespace().last()?;
    ([
        "algorithms",
        "approaches",
        "architectures",
        "classifiers",
        "methods",
        "models",
        "techniques",
    ]
    .contains(&head)
        && plain_phrase(subject, 5))
    .then_some(head)
}

fn plain_method_subject(subject: &str) -> Option<String> {
    // Lowercase the initial modifier only when it is a common adjective.
    let (first, rest) = subject.split_once(' ')?;
    if [
        "Classical",
        "Conventional",
        "Deep",
        "Shallow",
        "Statistical",
        "Traditional",
    ]
    .contains(&first)
    {
        return Some(format!("{} {rest}", first.to_ascii_lowercase()));
    }
    first
        .chars()
        .skip(1)
        .any(char::is_uppercase)
        .then(|| subject.to_owned())
}

fn audit_context(body: &str, protected: &[std::ops::Range<usize>]) -> Option<String> {
    let [at] = boundaries(body, " makes ", protected)[..] else {
        return None;
    };
    let (subject, predicate) = (&body[..at], &body[at + " makes ".len()..]);
    let (output, context) = predicate.split_once(" auditable, which matters ")?;
    let context = ["acutely ", "especially ", "particularly "]
        .into_iter()
        .find_map(|prefix| context.strip_prefix(prefix))?;
    let condition = context
        .strip_prefix("where ")
        .or_else(|| context.strip_prefix("when "))?;
    if !technical_subject(subject)
        || !plain_phrase(output, 6)
        || !academic_statement(condition, &protected_ranges(condition), false)
        || condition.contains([',', ':', ';'])
    {
        return None;
    }
    Some(format!(
        "{}, the ability to audit {output} is especially important. {subject} makes that possible.",
        capitalize(context)
    ))
}

fn legal_arrangement(body: &str, protected: &[std::ops::Range<usize>]) -> Option<String> {
    let [at] = boundaries(body, " allows ", protected)[..] else {
        return None;
    };
    let (subject, predicate) = (&body[..at], &body[at + " allows ".len()..]);
    let (action, purpose) = predicate.split_once(", which is the only lawful arrangement for ")?;
    let (object, action) = action.split_once(" to be ")?;
    let (participle, exception) = action.split_once(" without ")?;
    let verb = match participle {
        "analysed" => "analyse",
        "analyzed" => "analyze",
        "collected" => "collect",
        "processed" => "process",
        "trained" => "train",
        "tested" => "test",
        _ => return None,
    };
    if !technical_subject(subject)
        || !plain_phrase(object, 6)
        || words(exception).len() < 4
        || has_scope_risk(exception)
        || exception.contains([',', ':', ';'])
        || !plain_phrase(purpose, 8)
    {
        return None;
    }
    Some(format!(
        "The only lawful arrangement for {purpose} is to {verb} {object} without {exception}. {subject} makes that arrangement possible."
    ))
}

fn plain_phrase(text: &str, limit: usize) -> bool {
    let tokens = words(text);
    (1..=limit).contains(&tokens.len())
        && text
            .chars()
            .all(|ch| ch.is_alphanumeric() || matches!(ch, ' ' | '-' | '‑' | '–'))
        && !has_scope_risk(text)
        && !tokens
            .iter()
            .any(|word| matches!(word.normalized.as_str(), "and" | "or" | "as" | "of"))
}

fn technical_subject(subject: &str) -> bool {
    let protected = protected_ranges(subject);
    let Some(range) = protected.first() else {
        return false;
    };
    // The introductory citation stays with the named technique and claim.
    protected.len() == 1
        && range.end == subject.len()
        && subject[range.clone()].starts_with('(')
        && subject[range.clone()].contains(char::is_numeric)
        && plain_phrase(subject[..range.start].trim_end(), 6)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advances_chronology_and_preserves_the_evidence_and_scope() {
        let source = "Classical algorithms, principally tree ensembles, were applied first and remain the strongest performers on tabular flow features (Lee, 2022).";
        assert_eq!(revise_sentence(source).as_deref(), Some("The earliest work used classical algorithms, mainly tree ensembles, and these methods still perform best on tabular flow features (Lee, 2022)."));
        let source = "Deep architectures followed, on the argument that they learn representations and capture temporal dependencies that shallow models miss (Lee, 2022).";
        assert_eq!(revise_sentence(source).as_deref(), Some("Deep architectures came next. The argument for using them was that they learn representations and capture temporal dependencies that shallow models miss (Lee, 2022)."));
    }

    #[test]
    fn fronts_the_context_or_constraint_without_changing_its_strength() {
        let source = "Explainable artificial intelligence (Lee, 2022; Kim, 2021) makes detector output auditable, which matters acutely where an automated decision may later be examined in court.";
        assert_eq!(revise_sentence(source).as_deref(), Some("Where an automated decision may later be examined in court, the ability to audit detector output is especially important. Explainable artificial intelligence (Lee, 2022; Kim, 2021) makes that possible."));
        let source = "Federated learning (Lee, 2022) allows a shared model to be trained without any agency surrendering its records, which is the only lawful arrangement for cross-agency learning.";
        assert_eq!(revise_sentence(source).as_deref(), Some("The only lawful arrangement for cross-agency learning is to train a shared model without any agency surrendering its records. Federated learning (Lee, 2022) makes that arrangement possible."));
    }

    #[test]
    fn leaves_other_readings_alone() {
        for source in [
            "Classical algorithms, principally tree ensembles, were applied first but are not the strongest performers on tabular flow features (Lee, 2022).",
            "Deep architectures followed, on the argument that they work.",
            "Federated learning (Lee, 2022) allows a shared model to be trained without any agency surrendering its records, which is one lawful arrangement for cross-agency learning.",
            "A utility makes output auditable, which matters acutely when data are sensitive, unless the law provides otherwise.",
        ] {
            assert_eq!(revise_sentence(source), None, "{source}");
        }
    }

    #[test]
    fn preserves_a_count_and_both_actions_in_a_research_focus() {
        let source = "Three further approaches have since been pursued, each for a reason specific to this field.";
        assert_eq!(revise_sentence(source).as_deref(), Some("Three further approaches have since been pursued. Each was pursued for a reason specific to this field."));
        let source =
            "Robust machine learning examines how classifiers are evaded and hardened (Lee, 2025).";
        assert_eq!(revise_sentence(source).as_deref(), Some("Robust machine learning studies ways to evade classifiers and ways to harden them (Lee, 2025)."));
    }
}
