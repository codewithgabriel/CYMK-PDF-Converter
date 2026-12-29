//! Bounded reordering rules for explicit English grammatical relationships.
//! The templates copy facts, qualifiers, and attribution; they do not infer them.
use super::{
    academic_statement, boundaries, capitalize, has_scope_risk, lowercase_head, protected_ranges,
    words,
};

pub(super) fn revise_sentence(sentence: &str) -> Option<String> {
    let body = sentence.strip_suffix('.')?;
    if body.contains(['\n', '\r', '\t', '?', '!']) {
        return None;
    }
    front_causal_clause(body)
        .or_else(|| unpack_evidence_relative(body))
        .or_else(|| active_with_named_agent(body))
}

// A term's initial capital generally signals a sentence boundary, but may
// belong to a proper name. Only fold known common phrases and determiners.
fn confidently_lower_head(text: &str) -> Option<String> {
    let first = words(text);
    let lower = first.get(..2).and_then(|w| {
        matches!(
            (w[0].normalized.as_str(), w[1].normalized.as_str()),
            ("insider", "misuse")
                | ("external", "intrusion")
                | ("internal", "misuse")
                | ("network", "traffic")
                | ("machine", "learning")
                | ("data", "quality")
                | ("model", "performance")
        )
        .then(|| text[..w[0].range.end].to_lowercase() + &text[w[0].range.end..])
    });
    let candidate = lower.unwrap_or_else(|| lowercase_head(text));
    let head = first.first()?;
    if candidate != text
        || !text.starts_with(char::is_uppercase)
        || head.normalized == "i"
        || text[head.range.clone()]
            .chars()
            .skip(1)
            .any(char::is_uppercase)
    {
        Some(candidate)
    } else {
        // Could be an ordinary capitalised noun, or a name (e.g. Jordan).
        None
    }
}

fn risk_in_causal_scope(text: &str) -> bool {
    // In "X did not happen because Y", the negation can apply to the action
    // or to its explanation. Fronting the reason would pick an interpretation.
    let tokens = words(text);
    tokens
        .iter()
        .enumerate()
        .any(|(i, word)| match word.normalized.as_str() {
            "no" => {
                i == 0
                    || !matches!(
                        tokens[i - 1].normalized.as_str(),
                        "need" | "needs" | "needed" | "require" | "requires" | "required"
                    )
            }
            "not" | "never" | "only" | "unless" | "if" | "except" | "whether" | "claim"
            | "claims" | "claimed" | "think" | "thinks" | "thought" | "believe" | "believes"
            | "believed" | "report" | "reports" | "reported" | "say" | "says" | "said"
            | "argue" | "argues" | "argued" | "imply" | "implies" | "implied" | "suggest"
            | "suggests" | "suggested" | "find" | "finds" | "found" | "assume" | "assumes"
            | "assumed" | "show" | "shows" | "showed" | "demonstrate" | "demonstrates"
            | "demonstrated" | "expect" | "expects" | "expected" | "predict" | "predicts"
            | "predicted" | "indicate" | "indicates" | "indicated" | "state" | "states"
            | "stated" | "conclude" | "concludes" | "concluded" | "that" | "which" | "who" => true,
            value => value.ends_with("n't"),
        })
}

fn front_causal_clause(body: &str) -> Option<String> {
    let protection = protected_ranges(body);
    let positions = boundaries(body, ", because ", &protection);
    let [separator] = positions.as_slice() else {
        return None;
    };
    let effect = &body[..*separator];
    let rest = &body[*separator + ", because ".len()..];
    if effect.contains([',', ':', ';', '—', '–']) || risk_in_causal_scope(effect) {
        return None;
    }
    // Both alternatives leave any coordinated afterthought in its original
    // position. We only split it off for a pronoun-led independent clause,
    // so "because X, and Y" cannot become two causal assertions.
    let (reason, after) = match rest.split_once(", and ") {
        Some((reason, after)) => {
            let head = words(after);
            if !head.first().is_some_and(|word| {
                matches!(
                    word.normalized.as_str(),
                    "it" | "they" | "we" | "he" | "she"
                )
            }) || !academic_statement(after, &protected_ranges(after), false)
                || after.contains([',', ';', ':'])
                || !super::has_clear_finite_verb(after)
            {
                // "It appears only ..." is an unambiguous pronoun + finite
                // verb but is outside the general clause detector's list.
                const SIMPLE: &[&str] = &[
                    "it appears ",
                    "they appear ",
                    "it remains ",
                    "they remain ",
                    "it occurs ",
                    "they occur ",
                ];
                if !SIMPLE.iter().any(|head| after.starts_with(head))
                    || after.contains([',', ';', ':'])
                {
                    return None;
                }
            }
            // A reason itself can contain coordinate clauses. Restrict this
            // transform to a standalone reason with no second subject.
            if words(reason)
                .iter()
                .any(|word| matches!(word.normalized.as_str(), "and" | "or"))
            {
                return None;
            }
            (reason, Some(after))
        }
        None => (rest, None),
    };
    if reason.contains([',', ':', ';', '—', '–'])
        || risk_in_causal_scope(reason)
        || !words(reason).first().is_some_and(|word| {
            matches!(
                word.normalized.as_str(),
                "the" | "a" | "an" | "each" | "all" | "every" | "both"
            )
        })
        || !academic_statement(reason, &protected_ranges(reason), false)
        || (after.is_none() && !academic_statement(effect, &protected_ranges(effect), false))
    {
        return None;
    }
    if after.is_some()
        && !academic_statement(effect, &protected_ranges(effect), false)
        && !super::has_clear_finite_verb(effect)
        && !effect.contains(" requires no ")
    {
        return None;
    }
    let result = format!("Because {reason}, {}.", confidently_lower_head(effect)?);
    Some(match after {
        Some(after) => format!("{result} {}.", capitalize(after)),
        None => result,
    })
}

fn unpack_evidence_relative(body: &str) -> Option<String> {
    // Recast an object-relative "records whose errors the reviewers found"
    // with the doer before the verb. These resources can contain defects,
    // whereas "an analysis whose strengths ..." need not have that relation.
    const RESOURCES: &[&str] = &[
        "datasets",
        "documents",
        "files",
        "logs",
        "records",
        "reports",
        "sources",
        "tables",
    ];
    const OBJECTS: &[&str] = &[
        "bias",
        "defects",
        "errors",
        "faults",
        "flaws",
        "gaps",
        "inaccuracies",
        "omissions",
    ];
    const ADJECTIVES: &[&str] = &[
        "common",
        "hidden",
        "known",
        "missing",
        "repeated",
        "recurring",
        "serious",
        "systematic",
    ];
    const AGENTS: &[&str] = &[
        "analysts",
        "auditors",
        "audits",
        "inspections",
        "investigators",
        "researchers",
        "reviewers",
        "reviews",
        "tests",
    ];
    const VERBS: &[&str] = &[
        "find",
        "found",
        "have found",
        "identify",
        "identified",
        "have identified",
        "keep finding",
        "reveal",
        "revealed",
        "have revealed",
        "repeatedly find",
        "repeatedly found",
    ];
    let protection = protected_ranges(body);
    let relatives = boundaries(body, " whose ", &protection);
    let [relative] = relatives.as_slice() else {
        return None;
    };
    let left = &body[..*relative];
    if !words(left)
        .last()
        .is_some_and(|word| RESOURCES.contains(&word.normalized.as_str()))
    {
        return None;
    }
    let tail = &body[*relative + " whose ".len()..];
    if tail.contains([',', ';', ':']) || !protected_ranges(tail).is_empty() {
        return None;
    }
    let tokens = words(tail);
    let object_end = tokens
        .iter()
        .take(3)
        .position(|word| OBJECTS.contains(&word.normalized.as_str()))?;
    if !tokens[..object_end]
        .iter()
        .all(|word| ADJECTIVES.contains(&word.normalized.as_str()))
    {
        return None;
    }
    let object = &tail[..tokens[object_end].range.end];
    let subject_and_verb = tail[tokens[object_end].range.end..].strip_prefix(' ')?;
    let agent_tokens = words(subject_and_verb);
    let subject_end = agent_tokens
        .iter()
        .take(4)
        .position(|word| AGENTS.contains(&word.normalized.as_str()))?;
    if !agent_tokens[..subject_end].iter().all(|word| {
        matches!(
            word.normalized.as_str(),
            "the" | "independent" | "several" | "multiple" | "earlier" | "later"
        )
    }) {
        return None;
    }
    let agent = &subject_and_verb[..agent_tokens[subject_end].range.end];
    let finite = subject_and_verb[agent_tokens[subject_end].range.end..].strip_prefix(' ')?;
    if !VERBS.contains(&finite) {
        return None;
    }
    // Keep the restrictive qualification attached to the same noun and
    // leave surrounding contrast or attribution intact.
    if let Some((proposal, evidence)) =
        left.split_once(", but the evidence supporting it rests on ")
    {
        if let Some((method, task)) = proposal.split_once(" has been offered for ") {
            let method_words = words(method);
            if !method_words.is_empty()
                && method_words.len() <= 6
                && method.chars().all(|ch| ch.is_alphabetic() || ch == ' ')
                && !has_scope_risk(method)
                && super::meaning_markers(&super::expanded_tokens(method)).is_empty()
                && task.starts_with("detecting ")
                && task.chars().all(|ch| ch.is_alphabetic() || ch == ' ')
                && !has_scope_risk(task)
            {
                return Some(format!(
                    "{method} has been proposed for {task}. But the evidence for it comes from {evidence} in which {agent} {finite} {object}."
                ));
            }
        }
    }
    Some(format!("{left} in which {agent} {finite} {object}."))
}

fn active_with_named_agent(body: &str) -> Option<String> {
    // Use active voice only when the source provides an explicit human agent.
    // "By 2024", "by a threshold", and "by the time ..." are not agents.
    const HUMAN_AGENTS: &[&str] = &[
        "analyst",
        "analysts",
        "auditor",
        "auditors",
        "author",
        "authors",
        "committee",
        "editor",
        "editors",
        "engineer",
        "engineers",
        "investigator",
        "investigators",
        "officer",
        "officers",
        "operator",
        "operators",
        "reviewer",
        "reviewers",
        "researcher",
        "researchers",
        "team",
    ];
    const VERBS: &[&str] = &[
        "analyzed",
        "analysed",
        "assessed",
        "audited",
        "checked",
        "classified",
        "collected",
        "compared",
        "confirmed",
        "examined",
        "identified",
        "inspected",
        "measured",
        "recorded",
        "reviewed",
        "selected",
        "tested",
        "verified",
    ];
    if body.contains([',', ';', ':', '—', '–']) || !protected_ranges(body).is_empty() {
        return None;
    }
    let (patient_and_action, agent) = body.split_once(" by ")?;
    if agent.contains(" by ")
        || risk_in_causal_scope(patient_and_action)
        || risk_in_causal_scope(agent)
    {
        return None;
    }
    let agent_words = words(agent);
    if !(2..=4).contains(&agent_words.len())
        || !agent_words
            .first()
            .is_some_and(|word| matches!(word.normalized.as_str(), "the" | "an" | "a" | "our"))
        || !agent_words
            .last()
            .is_some_and(|word| HUMAN_AGENTS.contains(&word.normalized.as_str()))
        || agent_words
            .iter()
            .skip(1)
            .take(agent_words.len() - 2)
            .any(|word| {
                !matches!(
                    word.normalized.as_str(),
                    "external"
                        | "internal"
                        | "independent"
                        | "local"
                        | "audit"
                        | "research"
                        | "review"
                        | "study"
                        | "project"
                )
            })
    {
        return None;
    }
    let (patient_and_tense, verb) = patient_and_action.rsplit_once(' ')?;
    if !VERBS.contains(&verb) {
        return None;
    }
    let (patient, tense) = patient_and_tense.rsplit_once(' ')?;
    if !matches!(tense, "was" | "were")
        || !["The ", "A ", "An ", "This ", "These ", "Those "]
            .iter()
            .any(|prefix| patient.starts_with(prefix))
    {
        return None;
    }
    if words(patient).len() < 2 {
        return None;
    }
    Some(format!(
        "{} {verb} {}.",
        capitalize(agent),
        lowercase_head(patient)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brings_the_cause_forward_and_keeps_the_following_finding() {
        let input = "Insider misuse requires no extra access, because the analyst already holds valid credentials, and it appears only in the activity log.";
        let output = revise_sentence(input).unwrap();
        assert_eq!(output, "Because the analyst already holds valid credentials, insider misuse requires no extra access. It appears only in the activity log.");
        assert!(super::super::protected_details_match(input, &output));
    }

    #[test]
    fn unfolds_an_evidence_relative_into_subject_then_action_then_object() {
        let input = "The technique has been offered for detecting faults, but the evidence supporting it rests on benchmark datasets whose defects independent auditors keep finding.";
        let output = revise_sentence(input).unwrap();
        assert_eq!(output, "The technique has been proposed for detecting faults. But the evidence for it comes from benchmark datasets in which independent auditors keep finding defects.");
        assert!(super::super::protected_details_match(input, &output));
        assert_eq!(
            revise_sentence("The reports whose errors independent auditors found were archived."),
            None
        );
    }

    #[test]
    fn puts_an_explicit_agent_before_the_action() {
        assert_eq!(
            revise_sentence("The original packet files were reviewed by the independent auditors.")
                .as_deref(),
            Some("The independent auditors reviewed the original packet files.")
        );
        assert_eq!(
            revise_sentence("The original packet files were reviewed by the deadline."),
            None
        );
    }

    #[test]
    fn declines_ambiguous_scope_or_a_non_agent() {
        for input in [
            "The researcher did not flag the record, because the team already held enough data.",
            "The authors reported that the system broke, because the controller had a fault.",
            "The system holds records, because the controller is working, and the reviewer objects.",
            "The packet files were reviewed by the reviewers' deadline.",
            "The analysts employed experts whose work administrators often read.",
        ] {
            assert_eq!(revise_sentence(input), None, "{input}");
        }
    }
}
