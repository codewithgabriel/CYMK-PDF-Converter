//! Separate expected deliverables and measurements without changing their scope.
use super::{boundaries, protected_details_match, protected_ranges, words};

pub(super) fn revise_sentence(sentence: &str) -> Option<String> {
    let body = sentence.strip_suffix('.')?;
    let list = body.strip_prefix("The expected contributions are ")?;
    let protected = protected_ranges(list);
    if list.contains(['\n', '\r', '\t', '!', '?'])
        || [": ", "; "]
            .iter()
            .any(|separator| !boundaries(list, separator, &protected).is_empty())
    {
        return None;
    }

    let commas = boundaries(list, ", ", &protected);
    let [first, second, third, following @ ..] = commas.as_slice() else {
        return None;
    };
    let (first, second, third) = (*first, *second, *third);
    let (deliverable, code) = list[..first].split_once(" released with ")?;
    if !resource(deliverable)
        || words(deliverable)
            .iter()
            .any(|word| word.normalized == "released")
        || !["its code", "the code", "its source code", "the source code"].contains(&code)
    {
        return None;
    }
    let measurement = list[first + 2..second].strip_prefix("a measurement of ")?;
    let first_measurement = list[second + 2..third].strip_prefix("the first measurement of ")?;
    if ![measurement, first_measurement]
        .into_iter()
        .all(measurement_clause)
    {
        return None;
    }

    let final_start = third + 2 + "and ".len();
    let final_item = list[third + 2..].strip_prefix("and ")?;
    let final_resource = match following {
        [] => final_item,
        [relative] if list[relative + 2..].starts_with("for which ") => {
            &list[final_start..*relative]
        }
        _ => return None,
    };
    if !resource(final_resource) {
        return None;
    }
    let revised = format!(
        "One expected contribution is to release {deliverable} with {code}. The study is also expected to measure {measurement}. It is expected to provide the first measurement of {first_measurement}. Another expected contribution is {final_item}."
    );
    protected_details_match(sentence, &revised).then_some(revised)
}

fn resource(text: &str) -> bool {
    if !text.starts_with("a ") && !text.starts_with("an ") {
        return false;
    }
    let tokens = words(text);
    tokens.len() >= 3
        && !tokens.iter().any(|word| {
            matches!(
                word.normalized.as_str(),
                "and"
                    | "or"
                    | "but"
                    | "yet"
                    | "not"
                    | "only"
                    | "that"
                    | "which"
                    | "who"
                    | "if"
                    | "unless"
                    | "while"
                    | "although"
            )
        })
}

fn measurement_clause(text: &str) -> bool {
    (text.starts_with("what ") || text.starts_with("how "))
        && words(text).len() >= 4
        && [
            " and ",
            " or ",
            " but ",
            " yet ",
            " if ",
            " unless ",
            " while ",
            " although ",
        ]
        .iter()
        .all(|separator| !text.contains(separator))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separates_contributions_without_unlinking_the_case_qualifier() {
        let original = "The expected contributions are a reusable dataset audit procedure released with its code, a measurement of what leakage removal costs in reported performance, the first measurement of what holding all three robustness properties together costs, and an openly released synthetic record access generator for the insider misuse case, for which no public resource exists.";
        assert_eq!(revise_sentence(original).as_deref(), Some("One expected contribution is to release a reusable dataset audit procedure with its code. The study is also expected to measure what leakage removal costs in reported performance. It is expected to provide the first measurement of what holding all three robustness properties together costs. Another expected contribution is an openly released synthetic record access generator for the insider misuse case, for which no public resource exists."));
    }

    #[test]
    fn keeps_protected_citation_punctuation_and_respects_ambiguous_scope() {
        let original = "The expected contributions are a standard testing toolkit released with the source code, a measurement of how speed changes across 24 trials (Lee, 2021), the first measurement of how accuracy changes under temperature shifts, and an openly released calibration guide.";
        let revised = revise_sentence(original).unwrap();
        assert!(revised.contains("across 24 trials (Lee, 2021)"));
        assert!(revised.contains("the first measurement of how accuracy changes"));
        for modified in [
            original.replace("released with", "not released with"),
            original.replace("released with", "released with the toolkit released with"),
            original.replace("the first measurement", "a measurement"),
            original.replace("calibration guide", "calibration guide, if feasible"),
            original.replace("of how accuracy", "of how speed, precision, and accuracy"),
        ] {
            assert!(revise_sentence(&modified).is_none(), "{modified}");
        }
    }
}
