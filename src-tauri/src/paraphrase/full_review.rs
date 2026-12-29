use super::{boundaries, capitalize, lowercase_head, protected_ranges, words};

pub(super) fn revise_sentence(sentence: &str) -> Option<String> {
    let body = sentence.strip_suffix('.')?;

    front_sampling_detail(body)
        .or_else(|| reframe_first_step(body))
        .or_else(|| front_exclusive_location(body))
        .or_else(|| make_inventory_subject(body))
        .or_else(|| front_counted_items(body))
        .or_else(|| nominalize_paired_measurements(body))
        .or_else(|| reframe_route(body))
        .or_else(|| front_components(body))
        .or_else(|| reframe_explicit_need(body))
        .or_else(|| front_method_purpose(body))
        .map(|revision| format!("{revision}."))
}

fn front_sampling_detail(body: &str) -> Option<String> {
    let protected = protected_ranges(body);
    let commas = boundaries(body, ", ", &protected);
    let [opening, closing, ..] = commas.as_slice() else {
        return None;
    };
    let subject = &body[..*opening];
    let subject = subject
        .strip_prefix("A ")
        .map(|rest| format!("a {rest}"))
        .or_else(|| {
            subject
                .strip_prefix("The ")
                .map(|rest| format!("the {rest}"))
        })?;
    if ![
        " measurement",
        " study",
        " analysis",
        " audit",
        " survey",
        " review",
    ]
    .iter()
    .any(|ending| subject.ends_with(ending))
        || words(&subject).len() > 6
    {
        return None;
    }

    let detail = &body[*opening + 2..*closing];
    let predicate = &body[*closing + 2..];
    if ![
        "taken across ",
        "taken over ",
        "conducted across ",
        "conducted at ",
        "conducted during ",
        "carried out in ",
        "based on ",
    ]
    .iter()
    .any(|prefix| detail.starts_with(prefix))
        || detail.split_whitespace().count() > 12
        || ![
            "found ",
            "showed ",
            "recorded ",
            "identified ",
            "reported ",
            "documented ",
        ]
        .iter()
        .any(|prefix| predicate.starts_with(prefix))
        || [" although ", " but ", " because ", " unless ", " while "]
            .iter()
            .any(|clause| detail.contains(clause))
    {
        return None;
    }
    Some(format!("{}, {subject} {predicate}", capitalize(detail)))
}

fn reframe_first_step(body: &str) -> Option<String> {
    let (subject, action) = body.split_once(" began by ")?;
    let study_kind = subject
        .strip_prefix("This ")
        .or_else(|| subject.strip_prefix("The "))?;
    if ![
        "study",
        "audit",
        "review",
        "analysis",
        "investigation",
        "experiment",
    ]
    .contains(&study_kind)
    {
        return None;
    }
    let (first, alternative) = match action.split_once(" rather than ") {
        Some((first, alternative)) => (first, Some(alternative)),
        None => (action, None),
    };
    let (verb, object) = research_action(first)?;
    match alternative {
        Some(alternative) => {
            research_action(alternative)?;
            Some(format!(
                "{subject} first {verb} {object} rather than {alternative}"
            ))
        }
        None => Some(format!("{subject} first {verb} {object}")),
    }
}

fn research_action(action: &str) -> Option<(&'static str, &str)> {
    let (gerund, object) = action.split_once(' ')?;
    let verb = match gerund {
        "analysing" => "analysed",
        "analyzing" => "analyzed",
        "assuming" => "assumed",
        "checking" => "checked",
        "comparing" => "compared",
        "examining" => "examined",
        "measuring" => "measured",
        "reviewing" => "reviewed",
        "testing" => "tested",
        "verifying" => "verified",
        _ => return None,
    };
    if object.is_empty()
        || [
            " and ",
            " or ",
            " but ",
            " before ",
            " after ",
            " while ",
            " rather than ",
            ",",
            ";",
            ":",
        ]
        .iter()
        .any(|connector| object.contains(connector))
    {
        return None;
    }
    Some((verb, object))
}

fn front_exclusive_location(body: &str) -> Option<String> {
    let (verb, location) = body.strip_prefix("It ")?.split_once(" only in ")?;
    if !["appears", "occurs"].contains(&verb)
        || !location.starts_with("the ")
        || ![
            " log",
            " archive",
            " table",
            " record",
            " report",
            " register",
        ]
        .iter()
        .any(|ending| location.ends_with(ending))
        || words(location).len() > 7
        || [" and ", " or ", " that ", " if ", " when ", ",", ";", ":"]
            .iter()
            .any(|connector| location.contains(connector))
    {
        return None;
    }
    Some(format!(
        "{} is the only place it {verb}",
        capitalize(location)
    ))
}

fn make_inventory_subject(body: &str) -> Option<String> {
    let ((subject, inventory), verb, participle) = [
        (" hold ", "hold", "held"),
        (" holds ", "holds", "held"),
        (" store ", "store", "stored"),
        (" stores ", "stores", "stored"),
    ]
    .into_iter()
    .find_map(|(separator, verb, participle)| {
        body.split_once(separator)
            .map(|parts| (parts, verb, participle))
    })?;
    if ![
        " systems",
        " system",
        " databases",
        " database",
        " archives",
        " archive",
        " repositories",
        " repository",
    ]
    .iter()
    .any(|ending| subject.ends_with(ending))
        || words(subject).len() > 7
        || [" and ", " or ", " that ", " which ", ",", ";", ":"]
            .iter()
            .any(|connector| subject.contains(connector))
    {
        return None;
    }

    let protected = protected_ranges(inventory);
    let commas = boundaries(inventory, ", ", &protected);
    let [first, second, ..] = commas.as_slice() else {
        return None;
    };
    let conjunctions = boundaries(inventory, " and ", &protected);
    let [last_join] = conjunctions.as_slice() else {
        return None;
    };
    let first_item = words(&inventory[..*first]);
    if first_item.len() > 5
        || !first_item.last().is_some_and(|word| {
            word.normalized.ends_with('s')
                && !["access", "business", "progress", "status", "news"]
                    .contains(&word.normalized.as_str())
        })
        || last_join <= second
        || [
            " or ",
            " because ",
            " however ",
            " while ",
            " but ",
            " rather than ",
            " instead of ",
            ", including ",
            ", such as ",
            ", for example ",
            ", for instance ",
            ", notably ",
            ", namely ",
            ", especially ",
            ";",
            ":",
        ]
        .iter()
        .any(|connector| inventory.contains(connector))
    {
        return None;
    }

    let lower_subject = lowercase_generic_subject(subject)?;
    if inventory[*last_join..].contains(" that ") && !inventory[..*last_join].contains(" that ") {
        // Keep the parallel items together and set off the one with a
        // qualifying clause. The qualifier still belongs to the final item.
        let parallel_join = *commas.iter().filter(|&&at| at < *last_join).next_back()?;
        let head = &inventory[..parallel_join];
        let last_parallel = inventory[parallel_join + ", ".len()..*last_join].trim_end_matches(',');
        let qualified_item = &inventory[*last_join + " and ".len()..];
        let noun = subject.split_whitespace().last()?;
        return Some(format!(
            "{subject} {verb} {head} and {last_parallel}. The same {noun} also {verb} {qualified_item}"
        ));
    }
    Some(format!(
        "{} are {participle} in {lower_subject}",
        capitalize(inventory)
    ))
}

fn lowercase_generic_subject(subject: &str) -> Option<String> {
    let (opening, tail) = subject.split_once(' ')?;
    let is_article = ["The", "These", "Those", "A", "An"].contains(&opening);
    let is_generic = [
        "Automated",
        "Clinical",
        "Digital",
        "Document",
        "Electronic",
        "External",
        "Financial",
        "Internal",
        "Laboratory",
        "Law",
        "Manual",
        "Medical",
        "Public",
        "Research",
        "Retail",
        "Routine",
        "Shared",
        "Training",
    ]
    .contains(&opening);
    (is_article || (is_generic && !tail.chars().any(char::is_uppercase)))
        .then(|| format!("{} {tail}", opening.to_ascii_lowercase()))
}

fn front_counted_items(body: &str) -> Option<String> {
    let (items, difference) = body.split_once(" that ")?;
    let (verb, items) = ["face", "have", "encounter"].into_iter().find_map(|verb| {
        items
            .strip_prefix("They ")?
            .strip_prefix(verb)?
            .strip_prefix(' ')
            .map(|rest| (verb, rest))
    })?;
    let (count, noun) = items.split_once(' ')?;
    if !["two", "three", "four", "five", "six"].contains(&count)
        || ![
            "approaches",
            "factors",
            "options",
            "problems",
            "risks",
            "tasks",
            "threats",
            "variants",
        ]
        .contains(&noun)
    {
        return None;
    }
    let property = difference
        .strip_prefix("differ in ")
        .or_else(|| difference.strip_prefix("are different in "))?;
    // Keep the assertion about the count alongside the dimension of the
    // difference. Splitting them would give the same noun two short sentences.
    let (relation, dimensions) = match property {
        "kind" => ("of", "kinds"),
        "length" => ("of", "lengths"),
        "origin" => ("of", "origins"),
        "size" => ("of", "sizes"),
        "design" => ("with", "designs"),
        "duration" => ("with", "durations"),
        "frequency" => ("with", "frequencies"),
        "function" => ("with", "functions"),
        "purpose" => ("with", "purposes"),
        "scope" => ("with", "scopes"),
        "structure" => ("with", "structures"),
        "timing" => ("with", "timing"),
        _ => return None,
    };
    Some(format!(
        "They {verb} {count} {noun} {relation} different {dimensions}"
    ))
}

fn nominalize_paired_measurements(body: &str) -> Option<String> {
    let (head, verb, pair) = [(" measure how ", "measure"), (" measures how ", "measures")]
        .into_iter()
        .find_map(|(separator, verb)| {
            let (head, pair) = body.split_once(separator)?;
            Some((head, verb, pair))
        })?;
    let (first, second) = pair.split_once(" rather than how ")?;
    Some(format!(
        "{head} {verb} {} rather than {}",
        measurement_noun_phrase(first)?,
        measurement_noun_phrase(second)?
    ))
}

fn measurement_noun_phrase(phrase: &str) -> Option<String> {
    let (adjective, phrase) = phrase.split_once(' ')?;
    let quality = match adjective {
        "accurate" => "accuracy",
        "capable" => "capability",
        "difficult" => "difficulty",
        "easy" => "ease",
        "effective" => "effectiveness",
        "frequent" => "frequency",
        "large" => "size",
        "precise" => "precision",
        _ => return None,
    };
    let subject = phrase
        .strip_suffix(" is")
        .or_else(|| phrase.strip_suffix(" are"))?;
    let noun = subject.strip_prefix("the ")?;
    if words(noun).len() > 4
        || noun.is_empty()
        || noun
            .chars()
            .any(|ch| !(ch.is_alphabetic() || ch == ' ' || ch == '-'))
        || words(noun).iter().any(|word| {
            [
                "and", "or", "that", "when", "of", "even", "actually", "really",
            ]
            .contains(&word.normalized.as_str())
        })
    {
        return None;
    }
    Some(format!("the {quality} of {subject}"))
}

fn reframe_route(body: &str) -> Option<String> {
    let (subject, route, place) = [
        (" follows the familiar path through ", "the familiar path"),
        (" follows a familiar path through ", "a familiar path"),
        (" follows the usual route through ", "the usual route"),
        (" takes the usual route through ", "the usual route"),
    ]
    .into_iter()
    .find_map(|(separator, route)| {
        let (subject, place) = body.split_once(separator)?;
        Some((subject, route, place))
    })?;
    if words(subject).len() > 5
        || words(place).len() > 6
        || [subject, place].into_iter().any(|part| {
            part.contains([',', ';', ':'])
                || [
                    " and ", " or ", " that ", " but ", " when ", " which ", " only ",
                ]
                .iter()
                .any(|connector| part.contains(connector))
        })
    {
        return None;
    }
    let subject = lowercase_generic_subject(subject)?;
    Some(format!("For {subject}, {route} runs through {place}"))
}

fn front_components(body: &str) -> Option<String> {
    let (whole, parts) = body
        .split_once(" consists of ")
        .or_else(|| body.split_once(" is made up of "))?;
    if !(whole.starts_with("The ") || whole.starts_with("This "))
        || words(whole).len() > 6
        || whole.contains([',', ':', ';'])
        || words(whole).iter().any(|word| {
            ["and", "or", "that", "which", "whether"].contains(&word.normalized.as_str())
        })
    {
        return None;
    }
    let parts_words = words(parts);
    if !(2..=4).contains(&parts_words.len())
        || !parts
            .chars()
            .all(|ch| ch.is_alphabetic() || ch == ' ' || ch == '-' || ch.is_ascii_digit())
        || !parts_words.first().is_some_and(|word| {
            [
                "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
            ]
            .contains(&word.normalized.as_str())
                || word
                    .normalized
                    .parse::<usize>()
                    .is_ok_and(|number| number > 1)
        })
        || !parts_words.last().is_some_and(|word| {
            [
                "components",
                "elements",
                "layers",
                "levels",
                "modules",
                "parts",
                "phases",
                "sections",
                "stages",
                "steps",
            ]
            .contains(&word.normalized.as_str())
        })
        || parts_words
            .iter()
            .any(|word| ["and", "or", "only", "except"].contains(&word.normalized.as_str()))
    {
        return None;
    }
    Some(format!(
        "{} make up {}",
        capitalize(parts),
        lowercase_head(whole)
    ))
}

fn reframe_explicit_need(body: &str) -> Option<String> {
    let (head, requirement) = [
        ("There is a need for ", "What is needed is"),
        ("There was a need for ", "What was needed was"),
        (
            "There is therefore a need for ",
            "What is needed, therefore, is",
        ),
    ]
    .into_iter()
    .find_map(|(prefix, head)| {
        body.strip_prefix(prefix)
            .map(|requirement| (head, requirement))
    })?;
    if !(requirement.starts_with("a ")
        || requirement.starts_with("an ")
        || requirement.starts_with("the "))
        || requirement.contains([';', ':'])
        || requirement.contains(", and ")
        || requirement.contains(", but ")
    {
        return None;
    }
    Some(format!("{head} {requirement}"))
}

fn front_method_purpose(body: &str) -> Option<String> {
    let (subject, verb, detail) = [(" uses ", "uses"), (" used ", "used")]
        .into_iter()
        .find_map(|(separator, verb)| {
            body.split_once(separator)
                .map(|(subject, detail)| (subject, verb, detail))
        })?;
    if !["The ", "This ", "Our "]
        .iter()
        .any(|article| subject.starts_with(article))
        || !words(subject).last().is_some_and(|word| {
            [
                "analysis",
                "approach",
                "audit",
                "experiment",
                "framework",
                "model",
                "review",
                "study",
                "team",
            ]
            .contains(&word.normalized.as_str())
        })
        || words(subject).len() > 5
        || subject.contains([',', ';', ':'])
    {
        return None;
    }
    let (method, purpose) = detail.split_once(" to ")?;
    if method.is_empty()
        || words(method).len() > 9
        || !words(purpose).first().is_some_and(|word| {
            [
                "analyse", "analyze", "assess", "check", "compare", "estimate", "examine",
                "identify", "measure", "test", "track", "validate", "verify",
            ]
            .contains(&word.normalized.as_str())
        })
        || [subject, method, purpose].into_iter().any(|part| {
            part.contains([',', ';', ':'])
                || words(part).iter().any(|word| {
                    [
                        "and", "or", "that", "which", "who", "but", "whether", "if", "unless",
                        "only", "not", "rather", "than",
                    ]
                    .contains(&word.normalized.as_str())
                })
        })
        || purpose.contains(" to ")
    {
        return None;
    }
    let subject = if let Some(rest) = subject.strip_prefix("Our ") {
        format!("our {rest}")
    } else {
        lowercase_head(subject)
    };
    Some(format!("To {purpose}, {subject} {verb} {method}"))
}

#[cfg(test)]
mod tests {
    use super::revise_sentence;

    #[test]
    fn rephrases_known_sentence_structures() {
        let cases = [
            (
                "A later survey, conducted across 57 branches, recorded a fall in demand.",
                "Conducted across 57 branches, a later survey recorded a fall in demand.",
            ),
            (
                "This experiment began by testing the initial samples rather than assuming their purity.",
                "This experiment first tested the initial samples rather than assuming their purity.",
            ),
            (
                "The audit began by analysing the activity log.",
                "The audit first analysed the activity log.",
            ),
            (
                "It appears only in the audit log.",
                "The audit log is the only place it appears.",
            ),
            (
                "The two archives store sales records, invoices, receipts and correspondence.",
                "Sales records, invoices, receipts and correspondence are stored in the two archives.",
            ),
            (
                "Research databases hold lab records, survey responses, sensor readings and unpublished notes.",
                "Lab records, survey responses, sensor readings and unpublished notes are held in research databases.",
            ),
            (
                "A research archive stores survey records, floor plans, receipts and documents that have not been published.",
                "A research archive stores survey records, floor plans and receipts. The same archive also stores documents that have not been published.",
            ),
            (
                "They face three options that are different in scope.",
                "They face three options with different scopes.",
            ),
            (
                "The readings measure how frequent the faults are rather than how effective the repairs are.",
                "The readings measure the frequency of the faults rather than the effectiveness of the repairs.",
            ),
            (
                "The delivery driver takes the usual route through the valley.",
                "For the delivery driver, the usual route runs through the valley.",
            ),
            (
                "The reporting process consists of four linked stages.",
                "Four linked stages make up the reporting process.",
            ),
            (
                "There is therefore a need for a reliable sampling frame.",
                "What is needed, therefore, is a reliable sampling frame.",
            ),
            (
                "The study used daily logs to measure attendance during the trial.",
                "To measure attendance during the trial, the study used daily logs.",
            ),
        ];
        for (original, expected) in cases {
            assert_eq!(revise_sentence(original).as_deref(), Some(expected));
        }
    }

    #[test]
    fn leaves_unclear_scope_and_incomplete_text_unchanged() {
        for sentence in [
            "A later survey, based on receipts, may explain the drop.",
            "A later survey, conducted across several neighbourhoods in the city's east end between March and July, identified shortages.",
            "The study began by testing the samples and comparing the results.",
            "It appears only in the audit log when an administrator views the record.",
            "The two archives store sales records, invoices, receipts or notes.",
            "The archive stores a record, including purchase receipts, invoices and notes.",
            "The archive stores a dossier, packed with receipts, invoices and notes.",
            "Riverside databases store sales records, invoices, receipts and correspondence.",
            "They may face three options that are different in scope.",
            "The readings measure how frequent the faults even are rather than how effective the repairs are.",
            "The delivery driver takes the usual route through the valley when the bridge is open.",
            "The reporting process consists of four rounds and two sign-off stages.",
            "There was a need for a second trial, but funding ended.",
            "The study used daily logs only to estimate attendance.",
            "It appears only in the audit log?",
            "Résuméé",
        ] {
            assert_eq!(revise_sentence(sentence), None);
        }
    }

    #[test]
    fn purpose_fronting_still_obeys_the_number_order_guard() {
        let original = "The study used a ledger from 2022 to identify missing entries in 2023.";
        let revised = revise_sentence(original).expect("clear method and purpose");
        assert!(!super::super::protected_details_match(original, &revised));
    }
}
