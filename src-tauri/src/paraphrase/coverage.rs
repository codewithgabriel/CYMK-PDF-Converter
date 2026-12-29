use super::{
    academic_statement, boundaries, capitalize, lowercase_head, overlaps, protected_ranges, words,
};

/// Recognize narrow English constructions while carrying their original
/// qualifiers and evidence through the rewrite.
pub(super) fn revise_sentence(sentence: &str) -> Option<String> {
    let body = sentence.strip_suffix('.')?;
    if body.contains(['\n', '\r', '\t', '?', '!']) {
        return None;
    }
    reframe_objective(body)
        .or_else(|| reframe_required_action(body))
        .or_else(|| split_shared_actions(body))
        .or_else(|| foreground_separate_items(body))
        .or_else(|| name_enumerated_items(body))
        .or_else(|| split_independent_negatives(body))
        .or_else(|| foreground_document_location(body))
        .or_else(|| foreground_timing(body))
        .or_else(|| foreground_problem(body))
        .or_else(|| split_documented_detail(body))
        .map(|text| format!("{text}."))
}

fn reframe_objective(body: &str) -> Option<String> {
    let (subject, aim) = body.split_once(" aims to ")?;
    if ![
        "This study",
        "The study",
        "This report",
        "The report",
        "This project",
        "The project",
        "This investigation",
        "The investigation",
    ]
    .contains(&subject)
        || aim.is_empty()
        || aim.contains([';', ':'])
    {
        return None;
    }
    // A trailing coordination could have a separate matrix subject. Keep
    // objectives with a list of what the method can do as a single unit.
    let protected = protected_ranges(aim);
    for joining_word in [" and ", " but ", " yet "] {
        for pos in boundaries(aim, joining_word, &protected) {
            let following = &aim[pos + joining_word.len()..];
            if academic_statement(following, &protected_ranges(following), true) {
                return None;
            }
        }
    }
    Some(format!(
        "The aim of {} is to {aim}",
        lowercase_head(subject)
    ))
}

fn reframe_required_action(body: &str) -> Option<String> {
    if body == "This forces two decisions" {
        return Some("Two decisions are therefore necessary".into());
    }
    let (target, action) = body.strip_prefix("This forces ")?.split_once(" to ")?;
    if ![
        "the study",
        "the present study",
        "the analysis",
        "the team",
        "the investigators",
        "the researchers",
        "the experiment",
    ]
    .contains(&target)
        || action.is_empty()
    {
        return None;
    }
    let lead = capitalize(target);
    let verb = if ["the investigators", "the researchers"].contains(&target) {
        "are"
    } else {
        "is"
    };
    Some(format!("{lead} {verb} therefore forced to {action}"))
}

fn split_shared_actions(body: &str) -> Option<String> {
    let (subject, first) = [
        "This study",
        "The study",
        "This project",
        "The project",
        "The report",
        "The analysis",
        "The audit",
        "The review",
        "The team",
        "The framework",
    ]
    .into_iter()
    .find_map(|subject| {
        body.strip_prefix(subject)
            .and_then(|rest| rest.strip_prefix(' '))
            .map(|rest| (subject, rest))
    })?;
    const ACTIONS: &[&str] = &[
        "analyses",
        "analyzes",
        "assesses",
        "audits",
        "builds",
        "calculates",
        "checks",
        "collects",
        "compares",
        "describes",
        "develops",
        "documents",
        "estimates",
        "evaluates",
        "examines",
        "implements",
        "lists",
        "measures",
        "records",
        "reports",
        "reviews",
        "tests",
        "tracks",
        "validates",
        "verifies",
    ];
    let protected = protected_ranges(first);
    if first.contains([';', ':']) {
        return None;
    }
    for pos in boundaries(first, " and ", &protected) {
        let left = first[..pos].trim_end_matches(',');
        let right = &first[pos + " and ".len()..];
        let (left_verb, object) = left.split_once(' ')?;
        let (right_verb, tail) = right.split_once(' ')?;
        if !ACTIONS.contains(&left_verb)
            || !ACTIONS.contains(&right_verb)
            || tail.is_empty()
            || !object.split_whitespace().next().is_some_and(|word| {
                ["a", "an", "the", "this", "that", "these", "those", "its"].contains(&word)
            })
            || words(object).iter().skip(1).any(|word| {
                [
                    "as", "because", "which", "who", "that", "to", "if", "unless", "before",
                    "after", "while", "only", "whether",
                ]
                .contains(&word.normalized.as_str())
            })
            || words(tail).iter().any(|word| {
                ["if", "unless", "before", "after", "because", "while"]
                    .contains(&word.normalized.as_str())
            })
        {
            continue;
        }
        return Some(format!("{subject} {left}. It also {right}"));
    }
    None
}

struct SeparateItems<'a> {
    count: &'a str,
    category: &'a str,
    verb: &'a str,
    opening: &'a str,
    items: &'a str,
}

fn separate_items(body: &str) -> Option<SeparateItems<'_>> {
    let protected = protected_ranges(body);
    let [colon] = boundaries(body, ": ", &protected)[..] else {
        return None;
    };
    let lead = body[..colon].strip_suffix(", and each separately")?;
    let (subject, action) = lead.split_once(" have been ")?;
    let (count, noun) = subject.split_once(' ')?;
    let item_count = match count {
        "Two" => 2,
        "Three" => 3,
        "Four" => 4,
        "Five" => 5,
        _ => return None,
    };
    if !["approaches", "capabilities", "methods", "techniques"].contains(&noun) {
        return None;
    }
    let (verb, opening) = action
        .strip_suffix(" in response")
        .map_or((action, ""), |verb| (verb, "In response, "));
    if !["advanced", "developed", "introduced", "proposed"].contains(&verb) {
        return None;
    }
    let items = &body[colon + 2..];
    let protected = protected_ranges(items);
    let [join] = boundaries(items, " and ", &protected)[..] else {
        return None;
    };
    let before_join = items[..join].strip_suffix(',').unwrap_or(&items[..join]);
    let last_item = &items[join + " and ".len()..];
    let commas = boundaries(before_join, ", ", &protected);
    if commas.len() + 2 != item_count
        || before_join.split(", ").any(|item| item.trim().is_empty())
        || last_item.trim().is_empty()
        || !boundaries(last_item, ", ", &protected_ranges(last_item)).is_empty()
        || !boundaries(items, ";", &protected).is_empty()
        || !boundaries(items, " or ", &protected).is_empty()
        || boundaries(items, ", ", &protected).into_iter().any(|pos| {
            ["including ", "such as ", "namely ", "respectively "]
                .iter()
                .any(|prefix| items[pos + 2..].starts_with(prefix))
        })
    {
        return None;
    }
    Some(SeparateItems {
        count,
        category: noun,
        verb,
        opening,
        items,
    })
}

fn foreground_separate_items(body: &str) -> Option<String> {
    let SeparateItems {
        verb,
        opening,
        items,
        ..
    } = separate_items(body)?;
    let named_items = if opening.is_empty() {
        capitalize(items)
    } else {
        items.to_owned()
    };
    Some(format!(
        "{opening}{named_items} have each been {verb} separately"
    ))
}

pub(super) fn name_combination(sentence: &str, context: &str) -> Option<String> {
    let subject = ["This study", "The study", "This project", "The project"]
        .into_iter()
        .find(|subject| {
            sentence.strip_prefix(subject)
                == Some(" builds that combination and measures what it costs.")
        })?;
    let ranges = super::sentence_ranges(context, &protected_ranges(context));
    let [.., enumeration, gap] = ranges.as_slice() else {
        return None;
    };
    let gap = &context[gap.clone()];
    if !gap.starts_with("No study has combined them, and none has been evaluated ")
        || gap
            .strip_suffix('.')
            .and_then(split_independent_negatives)
            .is_none()
    {
        return None;
    }
    let SeparateItems {
        count, category, ..
    } = separate_items(context[enumeration.clone()].strip_suffix('.')?)?;
    Some(format!(
        "{subject} combines the {} {category}. It also measures what it costs.",
        count.to_ascii_lowercase()
    ))
}

fn split_independent_negatives(body: &str) -> Option<String> {
    let protected = protected_ranges(body);
    let [join] = boundaries(body, ", and none ", &protected)[..] else {
        return None;
    };
    let (left, right) = (&body[..join], &body[join + ", and ".len()..]);
    if !left.starts_with("No ")
        || left.contains([',', ':', ';'])
        || words(left).iter().any(|word| {
            ["that", "because", "when", "while", "whether", "until"]
                .contains(&word.normalized.as_str())
        })
        || !["has", "have", "had", "is", "are", "was", "were"]
            .contains(&right.strip_prefix("none ")?.split_whitespace().next()?)
        || !academic_statement(left, &protected_ranges(left), false)
        || !academic_statement(right, &protected_ranges(right), true)
    {
        return None;
    }
    // Keep the quantifier as the subject. It can refer to either the studies
    // or what they assessed, so expanding it would infer a referent.
    Some(format!("{left}. {}", capitalize(right)))
}

fn name_enumerated_items(body: &str) -> Option<String> {
    let protected = protected_ranges(body);
    let [at] = boundaries(body, ": ", &protected)[..] else {
        return None;
    };
    let lead = &body[..at];
    let items = &body[at + 2..];
    let (subject, enumeration) = [" uses ", " includes ", " covers ", " lists ", " contains "]
        .into_iter()
        .find_map(|verb| lead.split_once(verb))?;
    let (count, description) = enumeration.split_once(' ')?;
    let noun = description.split_whitespace().next_back()?;
    if ![
        "algorithms",
        "baselines",
        "categories",
        "components",
        "datasets",
        "methods",
        "metrics",
        "models",
        "phases",
        "sources",
        "stages",
        "techniques",
    ]
    .contains(&noun)
        || ![
            "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
        ]
        .contains(&count)
        || ![
            "experiment",
            "framework",
            "report",
            "study",
            "project",
            "work",
            "model",
            "system",
        ]
        .contains(&subject.split_whitespace().next_back()?)
        || words(subject).len() > 4
        || words(subject).iter().any(|word| {
            ["that", "which", "who", "because", "when", "if"].contains(&word.normalized.as_str())
        })
        || !items.contains(" and ")
        || items.contains(';')
        || !academic_statement(lead, &protected_ranges(lead), false)
    {
        return None;
    }
    Some(format!("{lead}. Those {noun} are {items}"))
}

fn foreground_document_location(body: &str) -> Option<String> {
    let protected = protected_ranges(body);
    let (pos, marker, verb) = [
        (" is given in ", "gives"),
        (" are given in ", "gives"),
        (" is shown in ", "shows"),
        (" are shown in ", "shows"),
        (" is described in ", "describes"),
        (" are described in ", "describes"),
        (" is listed in ", "lists"),
        (" are listed in ", "lists"),
        (" is presented in ", "presents"),
        (" are presented in ", "presents"),
        (" is reported in ", "reports"),
        (" are reported in ", "reports"),
    ]
    .into_iter()
    .find_map(|(marker, verb)| {
        let [pos] = boundaries(body, marker, &protected)[..] else {
            return None;
        };
        Some((pos, marker, verb))
    })?;
    let original_subject = body[..pos].trim_end_matches(',');
    let subject = lowercase_head(original_subject);
    let location = &body[pos + marker.len()..];
    let (kind, identifier) = location.split_once(' ')?;
    if subject == original_subject
        || original_subject.contains([';', ':'])
        || original_subject.contains(" that ")
        || original_subject.contains(" which ")
        || [" is ", " are ", " was ", " were "]
            .iter()
            .any(|verb| original_subject.contains(verb))
        || !["Section", "Table", "Figure", "Appendix"].contains(&kind)
        || identifier.is_empty()
        || !identifier
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '.')
    {
        return None;
    }
    Some(format!("{location} {verb} {subject}"))
}

fn foreground_timing(body: &str) -> Option<String> {
    let (main, time) = [
        "before training",
        "after training",
        "during training",
        "before use",
        "after use",
        "before deployment",
        "after deployment",
        "before testing",
        "after testing",
        "before screening",
        "after screening",
    ]
    .into_iter()
    .find_map(|time| {
        body.strip_suffix(time)
            .and_then(|main| main.strip_suffix(' '))
            .map(|main| (main, time))
    })?;
    let mut main_lower = lowercase_head(main);
    if let Some(tail) = main.strip_prefix("Every ") {
        main_lower = format!("every {tail}");
    }
    if main_lower == main || main.contains([',', ':', ';']) {
        return None;
    }
    let (_, descriptor) = [
        " is applied ",
        " are applied ",
        " was applied ",
        " were applied ",
        " is verified ",
        " are verified ",
        " was verified ",
        " were verified ",
        " is tested ",
        " are tested ",
        " was tested ",
        " were tested ",
        " is checked ",
        " are checked ",
        " was checked ",
        " were checked ",
    ]
    .into_iter()
    .find_map(|marker| main.split_once(marker))?;
    if words(descriptor).iter().any(|word| {
        [
            "and", "or", "that", "which", "who", "when", "where", "before", "after", "not", "only",
            "never", "without",
        ]
        .contains(&word.normalized.as_str())
    }) {
        return None;
    }
    Some(format!("{}, {main_lower}", capitalize(time)))
}

fn foreground_problem(body: &str) -> Option<String> {
    let (topic, problem) = body.split_once(" is that ")?;
    if ![
        "The weakness",
        "The problem",
        "The drawback",
        "The limitation",
    ]
    .contains(&topic)
        || problem.contains([',', ':', ';'])
        || !academic_statement(problem, &protected_ranges(problem), false)
    {
        return None;
    }
    Some(format!(
        "{}. That is {}",
        capitalize(problem),
        lowercase_head(topic)
    ))
}

fn split_documented_detail(body: &str) -> Option<String> {
    let protected = protected_ranges(body);
    let [pos] = boundaries(body, ", with ", &protected)[..] else {
        return None;
    };
    let main = &body[..pos];
    let detail = &body[pos + ", with ".len()..];
    if !boundaries(body, ": ", &protected).is_empty()
        || !boundaries(body, "; ", &protected).is_empty()
        || detail.contains(',')
    {
        return None;
    }
    // Only detach an explicitly documented action. For example, "with a
    // smaller sample" could describe a condition or how the main action ran.
    let tokens = words(detail);
    let detail_protected = protected_ranges(detail);
    let mut starts = tokens.iter().enumerate().filter(|(_, word)| {
        [
            "annotated",
            "consulted",
            "documented",
            "listed",
            "nominated",
            "published",
            "recorded",
            "reported",
            "stated",
            "verified",
        ]
        .contains(&word.normalized.as_str())
            && !overlaps(&detail_protected, &word.range)
    });
    let (start, participle) = starts.next()?;
    if !(1..=8).contains(&start) || starts.next().is_some() {
        return None;
    }
    let subject = detail[..participle.range.start].trim_end();
    if tokens[..start].iter().any(|word| {
        ["that", "which", "who", "whose", "or", "if", "being"].contains(&word.normalized.as_str())
    }) || tokens[start + 1..].iter().any(|word| {
        ["if", "unless", "while", "because", "where", "whether"].contains(&word.normalized.as_str())
    }) {
        return None;
    }
    let noun = tokens.get(start - 1)?.normalized.as_str();
    let plural = if tokens[..start].iter().any(|word| word.normalized == "and")
        || [
            "annotations",
            "assumptions",
            "choices",
            "data",
            "files",
            "limitations",
            "metrics",
            "parameters",
            "ranges",
            "records",
            "results",
            "servers",
            "sources",
            "values",
        ]
        .contains(&noun)
    {
        true
    } else if [
        "activity",
        "budget",
        "checksum",
        "decision",
        "horizon",
        "limitation",
        "mask",
        "metric",
        "procedure",
        "range",
        "rate",
        "sample",
        "source",
        "value",
    ]
    .contains(&noun)
    {
        false
    } else {
        return None;
    };

    let past = documentation_in_past(main)?;
    let auxiliary = match (past, plural) {
        (true, true) => "were",
        (true, false) => "was",
        (false, true) => "are",
        (false, false) => "is",
    };
    Some(format!(
        "{main}. {} {auxiliary} {}",
        capitalize(subject),
        &detail[participle.range.start..]
    ))
}

fn documentation_in_past(main: &str) -> Option<bool> {
    let protection = protected_ranges(main);
    let tokens = words(main);
    let visible: Vec<_> = tokens
        .iter()
        .filter(|word| !overlaps(&protection, &word.range))
        .collect();
    if visible.len() < 4
        || visible.iter().any(|word| {
            [
                "if",
                "unless",
                "whether",
                "not",
                "never",
                "claimed",
                "argued",
                "suggested",
                "believed",
                "assumed",
            ]
            .contains(&word.normalized.as_str())
        })
    {
        return None;
    }
    for word in visible.into_iter().skip(1).take(12) {
        match word.normalized.as_str() {
            "no" | "never" | "if" | "unless" | "when" | "because" | "which" | "that" | "of"
            | "who" | "may" | "might" | "could" | "should" | "would" | "have" | "has" | "had" => {
                return None
            }
            "was" | "were" | "released" | "published" | "collected" | "compiled" | "used" => {
                return Some(true)
            }
            "is" | "are" | "uses" => return Some(false),
            // Preserve the future modal in the original clause without
            // duplicating it and turning it into a second commitment.
            "will" => return None,
            _ => (),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{name_combination, revise_sentence};

    #[test]
    fn restructures_objectives_actions_lists_locations_and_timing() {
        let cases = [
            (
                "This project aims to assess the current specifications and compare the replacements.",
                "The aim of this project is to assess the current specifications and compare the replacements.",
            ),
            (
                "This forces the present study to document both decisions separately.",
                "The present study is therefore forced to document both decisions separately.",
            ),
            (
                "This study builds the prototype and measures what it costs.",
                "This study builds the prototype. It also measures what it costs.",
            ),
            (
                "The experiment uses three reference datasets: Alpha, Beta, and Gamma.",
                "The experiment uses three reference datasets. Those datasets are Alpha, Beta, and Gamma.",
            ),
            (
                "The complete results are presented in Figure 2.2.",
                "Figure 2.2 presents the complete results.",
            ),
            (
                "The appraisal of each experiment, and of the factors under study, is given in Section B.",
                "Section B gives the appraisal of each experiment, and of the factors under study.",
            ),
            (
                "Every sensor was verified against a reference instrument before use.",
                "Before use, every sensor was verified against a reference instrument.",
            ),
            (
                "The limitation is that the model requires the gradient during testing.",
                "The model requires the gradient during testing. That is the limitation.",
            ),
        ];
        for (source, expected) in cases {
            assert_eq!(
                revise_sentence(source).as_deref(),
                Some(expected),
                "{source}"
            );
        }
    }

    #[test]
    fn keeps_scope_and_attribution_when_a_structure_is_unclear() {
        for source in [
            "This study aims to test the hypothesis, and the audit found evidence for it.",
            "This project reports the cost if an error occurs and estimates the total.",
            "The report estimates the cost to confirm the permit and describes the timeline.",
            "The results are presented in Table 3 with the confidence intervals.",
            "The data were verified with a reference that lists requirements before use.",
            "The concern is that the audit may have failed.",
            "The sponsor claims the study aims to examine the data.",
        ] {
            assert_eq!(revise_sentence(source), None, "{source}");
        }
    }

    #[test]
    fn names_separate_items_directly_and_splits_independent_negatives() {
        for (source, expected) in [
            (
                "Three approaches have been proposed in response, and each separately: inspection, testing with local data, and verification.",
                "In response, inspection, testing with local data, and verification have each been proposed separately.",
            ),
            (
                "Two methods have been developed, and each separately: validation and verification.",
                "Validation and verification have each been developed separately.",
            ),
            (
                "No study has assessed them together, and none has been evaluated with the revised protocol.",
                "No study has assessed them together. None has been evaluated with the revised protocol.",
            ),
        ] {
            assert_eq!(revise_sentence(source).as_deref(), Some(expected));
            assert!(super::super::protected_details_match(source, expected));
        }
        for source in [
            "Three approaches have been proposed in response, and each separately: inspection and verification.",
            "Three approaches have been proposed in response, and each separately: inspection, including on-site testing, and verification.",
            "Three methods have been developed, and each separately: inspection or auditing, testing, and verification.",
            "No study has shown that the samples are suitable, and none has been tested under pressure.",
            "The budget was limited, and none has been evaluated under the revised protocol.",
        ] {
            assert_eq!(revise_sentence(source), None, "{source}");
        }
    }

    #[test]
    fn names_what_the_study_combines_when_the_list_is_explicit() {
        let enumeration =
            "Two approaches have been proposed, and each separately: inspection and testing.";
        let gap =
            "No study has combined them, and none has been evaluated with the revised protocol.";
        let source = "This study builds that combination and measures what it costs.";
        let context = format!("{enumeration} {gap} ");
        let draft = "This study combines the two approaches. It also measures what it costs.";
        assert_eq!(name_combination(source, &context).as_deref(), Some(draft));
        assert!(super::super::protected_details_match(source, draft));
        assert!(
            super::super::review_sentences(&format!("{context}{source}"), true)
                .0
                .ends_with(draft)
        );
        assert_eq!(name_combination(source, gap), None);
        assert_eq!(
            name_combination(source, &format!("{enumeration} Evaluation was completed.")),
            None
        );
        assert_eq!(
            name_combination(
                "This study builds a combination and measures what it costs.",
                &context
            ),
            None
        );
    }

    #[test]
    fn splits_separately_documented_details_and_keeps_tense() {
        for (source, expected) in [
            (
                "The report was released last year, with test activity recorded separately.",
                "The report was released last year. Test activity was recorded separately.",
            ),
            (
                "Searches were run in the main catalogue, with preprint servers consulted only for accepted work.",
                "Searches were run in the main catalogue. Preprint servers were consulted only for accepted work.",
            ),
            (
                "The settings are tuned locally, with the budget and the sampled ranges recorded for reproducibility.",
                "The settings are tuned locally. The budget and the sampled ranges are recorded for reproducibility.",
            ),
        ] {
            assert_eq!(revise_sentence(source).as_deref(), Some(expected));
        }
        for source in [
            "The data might be released later, with red team activity recorded separately.",
            "The record is available to researchers, with a valid permit.",
            "The update was released in October, with some results recorded if available.",
            "The report claimed that the settings were tuned locally, with the results documented separately.",
        ] {
            assert_eq!(revise_sentence(source), None, "{source}");
        }
    }
}
