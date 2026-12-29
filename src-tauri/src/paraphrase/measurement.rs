//! Separate the basis of a measurement from what the measurement found.
use super::{academic_statement, boundaries, capitalize, protected_ranges, words};

pub(super) fn revise_sentence(sentence: &str) -> Option<String> {
    let body = sentence.strip_suffix('.')?;
    let protected = protected_ranges(body);
    let commas = boundaries(body, ", ", &protected);
    let [opening, closing, ..] = commas.as_slice() else {
        return None;
    };
    let subject = &body[..*opening];
    let tokens = words(subject);
    let [article, .., noun] = tokens.as_slice() else {
        return None;
    };
    if !(2..=6).contains(&tokens.len())
        || !["a", "an", "this", "the"].contains(&article.normalized.as_str())
    {
        return None;
    }
    let basis = &body[*opening + 2..*closing];
    let basis = match noun.normalized.as_str() {
        "measurement" => basis.strip_prefix("taken across "),
        "analysis" | "audit" | "review" | "study" | "survey" => basis
            .strip_prefix("conducted across ")
            .or_else(|| basis.strip_prefix("carried out across ")),
        _ => None,
    }?;
    let findings = &body[*closing + 2..];
    if words(basis).len() < 3
        || !["found ", "showed ", "recorded ", "identified ", "reported "]
            .iter()
            .any(|verb| findings.starts_with(verb))
        || basis.contains([';', ':', '\n', '\t'])
        || words(basis).iter().any(|word| {
            [
                "only", "but", "although", "since", "because", "unless", "while", "if",
            ]
            .contains(&word.normalized.as_str())
        })
    {
        return None;
    }
    // A trailing result can be separated only when it already stands on its
    // own. Keep the connector and all numerical observations in source order.
    let result = boundaries(findings, ", so ", &protected_ranges(findings));
    match result.as_slice() {
        [] => Some(format!(
            "{subject} covered {basis}. {}.",
            state_finding(findings)
        )),
        [at] => {
            let outcome = &findings[*at + ", so ".len()..];
            if !academic_statement(outcome, &protected_ranges(outcome), true)
                || !words(outcome).first().is_some_and(|word| {
                    [
                        "a", "an", "the", "this", "these", "those", "it", "we", "they",
                    ]
                    .contains(&word.normalized.as_str())
                })
            {
                return None;
            }
            Some(format!(
                "{subject} covered {basis}. {}. {} {outcome}.",
                state_finding(&findings[..*at]),
                capitalize("so")
            ))
        }
        _ => None,
    }
}

fn state_finding(finding: &str) -> String {
    let (verb, predicate) = finding.split_once(' ').unwrap_or((finding, ""));
    for (ongoing, past) in [(" rising from ", "rose"), (" falling from ", "fell")] {
        if let Some((metric, range)) = predicate.split_once(ongoing) {
            let metric_words = words(metric);
            let neutral_metric = metric.starts_with("the ")
                && (2..=6).contains(&metric_words.len())
                && metric_words.last().is_some_and(|word| {
                    ["count", "rate", "score", "share"].contains(&word.normalized.as_str())
                })
                && metric
                    .chars()
                    .all(|ch| ch.is_alphabetic() || matches!(ch, ' ' | '-'))
                && !super::has_scope_risk(metric);
            if matches!(verb, "found" | "showed")
                && neutral_metric
                && range.starts_with(|ch: char| ch.is_ascii_digit())
                && range.contains(" to ")
                && !super::has_scope_risk(range)
                && words(range).iter().all(|word| {
                    ["in", "the", "period", "year", "years", "to", "from"]
                        .contains(&word.normalized.as_str())
                        || word.normalized.chars().all(|ch| ch.is_ascii_digit())
                })
            {
                if let Some((first_value, first_period, second_value, second_period)) =
                    two_periods(range)
                {
                    return format!(
                        "It {verb} that {metric} was {first_value} in {first_period} and {past} to {second_value} in {second_period}"
                    );
                }
                return format!("It {verb} that {metric} {past} from {range}");
            }
        }
    }
    format!("It {finding}")
}

fn two_periods(range: &str) -> Option<(&str, &str, &str, &str)> {
    let (first_value, rest) = range.split_once(" in ")?;
    let rest = rest.strip_prefix("the period ").unwrap_or(rest);
    let mut separators = rest.match_indices(" to ");
    separators.next()?;
    let (change, _) = separators.next()?;
    let first_period = &rest[..change];
    let (second_value, second_period) = rest[change + " to ".len()..].split_once(" in ")?;
    let second_period = second_period
        .strip_prefix("the period ")
        .unwrap_or(second_period);
    let is_year = |year: &str| year.len() == 4 && year.bytes().all(|byte| byte.is_ascii_digit());
    let is_period = |period: &str| {
        period
            .split_once(" to ")
            .is_some_and(|(start, end)| is_year(start) && is_year(end))
    };
    let is_value = |value: &str| {
        value.starts_with(|ch: char| ch.is_ascii_digit())
            && value.ends_with(|ch: char| ch.is_ascii_digit())
            && value
                .bytes()
                .all(|byte| byte.is_ascii_digit() || b",.".contains(&byte))
    };
    (is_value(first_value)
        && is_value(second_value)
        && is_period(first_period)
        && is_period(second_period))
    .then_some((first_value, first_period, second_value, second_period))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separates_the_sampling_basis_findings_and_consequence() {
        let sentence = "A second measurement, taken across 26 verified observation days, found the error rate rising from 12.1 in 2012 to 17.5 in 2024, so a model trained once does not stay current.";
        let revised = revise_sentence(sentence).unwrap();
        assert_eq!(revised, "A second measurement covered 26 verified observation days. It found that the error rate rose from 12.1 in 2012 to 17.5 in 2024. So a model trained once does not stay current.");
        assert!(super::super::protected_details_match(sentence, &revised));
    }

    #[test]
    fn preserves_a_finding_with_a_relative_or_open_ended_range() {
        for finding in [
            "found the error rate rising from 12 to 18 while the new instrument was in use",
            "found the rate that mattered rising from 12 in 2012 to 18 in 2024",
            "found the error rate rising from 12 in 2012",
        ] {
            assert_eq!(state_finding(finding), format!("It {finding}"));
        }
    }

    #[test]
    fn attaches_each_value_to_its_period_and_keeps_the_trend() {
        let source = "found the error rate falling from 17.5 in the period 2015 to 2017 to 12.1 in 2019 to 2024";
        let draft = "It found that the error rate was 17.5 in 2015 to 2017 and fell to 12.1 in 2019 to 2024";
        assert_eq!(state_finding(source), draft);
        assert!(super::super::protected_details_match(source, draft));
        assert!(two_periods("17.5 in 2015 to 12.1 in 2024").is_none());
    }

    #[test]
    fn leaves_a_scoped_basis_or_an_unfinished_result_alone() {
        for source in [
            "The survey, conducted across three sites only, found a recurring fault.",
            "The survey, conducted across three coastal sites, found that results varied, so much so that the mean was unreliable.",
            "The counter, taken across three coastal sites, found a recurring fault.",
        ] {
            assert!(revise_sentence(source).is_none(), "{source}");
        }
    }
}
