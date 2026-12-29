//! Put findings and their basis into direct sentences while keeping the
//! measurement, attribution and reason attached to the same claim.
use super::{
    academic_statement, boundaries, has_scope_risk, protected_details_match, protected_ranges,
    words,
};

pub(super) fn revise_sentence(sentence: &str) -> Option<String> {
    let body = sentence.strip_suffix('.')?;
    if body.contains(['\n', '\r', '\t']) {
        return None;
    }
    random_split_practice(body)
        .or_else(|| measured_change(body))
        .or_else(|| documented_prevalence(body))
        .or_else(|| unreleased_evidence(body))
        .filter(|draft| protected_details_match(sentence, draft))
}

fn random_split_practice(body: &str) -> Option<String> {
    let (subject, practice) = body.split_once(" are commonly trained and tested on ")?;
    let subject = match subject {
        "Models" => "model",
        "Classifiers" => "classifier",
        "Predictors" => "predictor",
        _ => return None,
    };
    if practice != "randomly split data" {
        // The parser can first resolve whether a following relative clause
        // means the data or the way they were split.
        return None;
    }
    Some(format!(
        "A random split of the data is common in {subject} training and testing."
    ))
}

fn measured_change(body: &str) -> Option<String> {
    let (measurement, tail) = body.strip_prefix("The ")?.split_once(" measurement ")?;
    let (context, content) = tail
        .strip_prefix("obtained for ")?
        .split_once(", in which ")?;
    if !["this study", "the study", "this report", "the report"].contains(&context)
        || !["change", "drift", "trend", "growth", "decline"].contains(&measurement)
    {
        return None;
    }
    let [at] = boundaries(content, ", ", &protected_ranges(content))[..] else {
        return None;
    };
    let (result, interpretation) = (&content[..at], &content[at + 2..]);
    let interpretation = interpretation
        .strip_prefix("shows that ")
        .filter(|claim| {
            academic_statement(claim, &protected_ranges(claim), true) && !has_scope_risk(claim)
        })
        .or_else(|| {
            (interpretation == "shows this is not marginal").then_some("the change is not marginal")
        })?;
    if !academic_statement(result, &protected_ranges(result), false)
        || !words(result).iter().any(|word| {
            ["rose", "fell", "increased", "decreased", "grew", "declined"]
                .contains(&word.normalized.as_str())
        })
        || has_scope_risk(result)
    {
        return None;
    }
    Some(format!(
        "{}, according to the {measurement} measurement for {context}. That result shows that {interpretation}.",
        super::capitalize(result)
    ))
}

fn documented_prevalence(body: &str) -> Option<String> {
    let (claim, contrast) = body
        .split_once(", yet ")
        .map_or((body, None), |(claim, tail)| (claim, Some(tail)));
    let claim = claim
        .strip_suffix("as prevalent and reactively detected")?
        .trim_end();
    let (source, category) = claim.split_once(" document ")?;
    let source = match source {
        "Oversight bodies" => "oversight bodies",
        "Auditors" => "auditors",
        "Regulators" => "regulators",
        "Inspectors" => "inspectors",
        _ => return None,
    };
    if ![
        "this category",
        "this problem",
        "this activity",
        "this practice",
    ]
    .contains(&category)
    {
        return None;
    }
    let claim = format!(
        "According to documentation from {source}, {category} is common and detection is reactive."
    );
    match contrast {
        Some(tail) => Some(format!(
            "{claim} {}",
            unreleased_evidence(&format!("Yet {tail}"))?
        )),
        None => Some(claim),
    }
}

fn unreleased_evidence(body: &str) -> Option<String> {
    let (transition, body) = body
        .strip_prefix("Yet ")
        .map_or(("", body), |body| ("Yet ", body));
    let (claim, verb) = body.split_once(", because the data on which to do so ")?;
    if !["has never been released", "have never been released"].contains(&verb) {
        return None;
    }
    let (subject, object) = claim.split_once(" does not address ")?;
    let lower_subject = match subject {
        "The detection literature" | "the detection literature" => "the detection literature",
        "The literature" | "the literature" => "the literature",
        "The published research" | "the published research" => "the published research",
        _ => return None,
    };
    if !["it", "this issue", "this problem"].contains(&object) {
        return None;
    }
    let article = if transition.is_empty() { "The" } else { "the" };
    Some(format!(
        "{transition}{article} data needed to study {object} {verb}. That is why {lower_subject} does not cover {object}."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_random_data_splitting_the_subject_after_the_parser_resolves_the_relative_clause() {
        let first = "Models are commonly trained and tested on randomly split data.";
        assert_eq!(
            revise_sentence(first).as_deref(),
            Some("A random split of the data is common in model training and testing.")
        );
        assert!(revise_sentence("Classifiers are commonly trained and tested on randomly split data, which lets the model use future traffic (Lee, 2022).").is_none());
    }

    #[test]
    fn gives_the_measured_result_a_full_sentence_before_the_inference() {
        let source = "The drift measurement obtained for this study, in which the error rate rose by roughly 15% across eight years, shows this is not marginal.";
        let expected = "The error rate rose by roughly 15% across eight years, according to the drift measurement for this study. That result shows that the change is not marginal.";
        assert_eq!(revise_sentence(source).as_deref(), Some(expected));
    }

    #[test]
    fn keeps_attribution_and_links_the_literature_gap_to_missing_data() {
        let source = "Regulators document this practice as prevalent and reactively detected, yet the literature does not address it, because the data on which to do so have never been released.";
        let expected = "According to documentation from regulators, this practice is common and detection is reactive. Yet the data needed to study it have never been released. That is why the literature does not cover it.";
        assert_eq!(revise_sentence(source).as_deref(), Some(expected));
    }

    #[test]
    fn does_not_assume_scope_with_qualified_or_unrelated_patterns() {
        for source in [
            "Models are commonly trained and tested on randomly split data, which excludes 42 samples.",
            "Models are commonly trained and tested on randomly split data if resources permit.",
            "Models are commonly trained and tested on randomly split data from the author's own records.",
            "The drift measurement obtained for this study, in which the error rate fell only if the new filter was used, shows this is not marginal.",
            "Auditors document this category as occasionally prevalent and reactively detected.",
            "The literature does not address it because the data on which to do so has never been released.",
        ] {
            assert!(revise_sentence(source).is_none(), "{source}");
        }
    }
}
