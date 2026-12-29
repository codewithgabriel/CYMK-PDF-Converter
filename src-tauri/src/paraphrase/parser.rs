//! Ask a local English parser for clause boundaries. Rust decides the edits.
use super::{boundaries, protected_details_match, protected_ranges, words};
use serde::Deserialize;
use std::{
    env,
    ffi::OsString,
    io::{Read, Write},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

const SCRIPT: &str = include_str!("parser.py");
const MAX_INPUT_BYTES: usize = 1024 * 1024;
const MAX_SENTENCES: usize = 3_000;
const MAX_SENTENCE_BYTES: usize = 4 * 1024;
const MAX_OUTPUT_BYTES: usize = 48 * MAX_SENTENCES;
const TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum Kind {
    And,
    But,
    Yet,
    Whereas,
    Consequence,
    SplitData,
    Schedule,
}

#[derive(Deserialize)]
struct Boundary {
    offset: usize,
    kind: Kind,
}

pub(super) fn propose(sentences: &[&str]) -> Result<Vec<Option<String>>, ()> {
    if sentences.len() > MAX_SENTENCES
        || sentences
            .iter()
            .map(|sentence| sentence.len())
            .sum::<usize>()
            > MAX_INPUT_BYTES
    {
        return Err(());
    }
    let input = serde_json::to_vec(
        &sentences
            .iter()
            .map(|sentence| {
                if sentence.len() <= MAX_SENTENCE_BYTES {
                    *sentence
                } else {
                    ""
                }
            })
            .collect::<Vec<_>>(),
    )
    .map_err(|_| ())?;
    let deadline = Instant::now() + TIMEOUT;
    let executable = env::var_os("INKWELL_SPACY_PYTHON").filter(|value| !value.is_empty());
    let executables = match executable {
        Some(value) => vec![value],
        None if cfg!(windows) => vec![OsString::from("python"), OsString::from("python3")],
        None => vec![OsString::from("python3"), OsString::from("python")],
    };
    let output = executables
        .iter()
        .find_map(|python| run(python, SCRIPT, &input, deadline).ok())
        .ok_or(())?;
    let response: Vec<Option<Boundary>> = serde_json::from_slice(&output).map_err(|_| ())?;
    if response.len() != sentences.len() {
        return Err(());
    }
    Ok(response
        .into_iter()
        .zip(sentences)
        .map(|(boundary, source)| boundary.and_then(|boundary| apply(source, &boundary)))
        .collect())
}

fn run(python: &OsString, script: &str, input: &[u8], deadline: Instant) -> Result<Vec<u8>, ()> {
    if Instant::now() >= deadline {
        return Err(());
    }
    let mut command = Command::new(python);
    command
        .args(["-B", "-c", script])
        .env("OMP_NUM_THREADS", "1")
        .env("OPENBLAS_NUM_THREADS", "1")
        .env("MKL_NUM_THREADS", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = command.spawn().map_err(|_| ())?;
    let outcome = (|| {
        let mut stdin = child.stdin.take().ok_or(())?;
        let stdout = child.stdout.take().ok_or(())?;
        let input = input.to_owned();
        let (sent, write_result) = mpsc::sync_channel(1);
        let (read, read_result) = mpsc::sync_channel(1);
        thread::Builder::new()
            .spawn(move || {
                let outcome = stdin.write_all(&input);
                drop(stdin);
                let _ = sent.send(outcome);
            })
            .map_err(|_| ())?;
        thread::Builder::new()
            .spawn(move || {
                let mut output = Vec::new();
                let outcome = stdout
                    .take((MAX_OUTPUT_BYTES + 1) as u64)
                    .read_to_end(&mut output)
                    .map(|_| output);
                let _ = read.send(outcome);
            })
            .map_err(|_| ())?;
        loop {
            if let Some(status) = child.try_wait().map_err(|_| ())? {
                if !status.success() {
                    return Err(());
                }
                break;
            }
            let time_left = deadline.saturating_duration_since(Instant::now());
            if time_left.is_zero() {
                return Err(());
            }
            thread::sleep(time_left.min(Duration::from_millis(15)));
        }
        write_result
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .map_err(|_| ())?
            .map_err(|_| ())?;
        let output = read_result
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .map_err(|_| ())?
            .map_err(|_| ())?;
        if output.len() > MAX_OUTPUT_BYTES {
            return Err(());
        }
        Ok(output)
    })();
    if outcome.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    outcome
}

fn apply(source: &str, boundary: &Boundary) -> Option<String> {
    let (separator, opening) = match boundary.kind {
        Kind::And => (", and ", "And "),
        Kind::But => (", but ", "But "),
        Kind::Yet => (", yet ", "Yet "),
        Kind::Whereas => (", whereas ", "By contrast, "),
        Kind::Consequence => (", which ", "That "),
        Kind::SplitData => (", which ", "That split "),
        Kind::Schedule => (", which ", "That "),
    };
    let protection = protected_ranges(source);
    if !boundaries(source, separator, &protection).contains(&boundary.offset) {
        return None;
    }
    let left = &source[..boundary.offset];
    let right = &source[boundary.offset + separator.len()..];
    if words(left).len() < 4
        || words(right).len() < 3
        || left.ends_with(|c: char| c.is_whitespace() || matches!(c, '.' | '?' | '!'))
        || !source.ends_with('.')
    {
        return None;
    }
    match boundary.kind {
        Kind::Consequence if !right.starts_with("is why ") && !right.starts_with("means ") => {
            return None;
        }
        Kind::SplitData
            if !left.ends_with(" split data")
                || !(right.starts_with("lets ")
                    || right.starts_with("allows ")
                    || right.starts_with("let ")
                    || right.starts_with("allowed ")) =>
        {
            return None;
        }
        Kind::Schedule
            if !(left.ends_with(" completed") || left.ends_with(" finished"))
                || !right.starts_with("advances the schedule ") =>
        {
            return None;
        }
        _ => {}
    }
    let proposed = format!("{left}. {opening}{right}");
    if !protected_details_match(source, &proposed) {
        return None;
    }
    // Refine the wording after the split. The parser's boundaries and the
    // link between the clauses are the basis of this draft.
    Some(super::copyedit(
        source,
        super::reframe_parsed_sentences(source, proposed),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_refine_the_parser_draft_and_keep_protected_details() {
        let source = "Oversight bodies measured 42 signals, yet researchers use two different forms in order to record the results (Lee, 2019).";
        let boundary = Boundary {
            offset: source.find(", yet ").unwrap(),
            kind: Kind::Yet,
        };
        assert_eq!(
            apply(source, &boundary).as_deref(),
            Some("Oversight bodies measured 42 signals. Yet researchers use two different forms to record the results (Lee, 2019).")
        );
    }

    #[test]
    fn rules_can_rebuild_a_clause_after_the_parser_split() {
        let source = "Models are commonly trained and tested on randomly split data, which lets the model observe future traffic (Lee, 2019).";
        let boundary = Boundary {
            offset: source.find(", which ").unwrap(),
            kind: Kind::SplitData,
        };
        assert_eq!(
            apply(source, &boundary).as_deref(),
            Some("A random split of the data is common in model training and testing. That split lets the model observe future traffic (Lee, 2019).")
        );
    }

    #[test]
    fn keeps_the_link_and_citation_when_splitting_additive_clauses() {
        let source = "The lab inspected each optical sensor before the calibration tests, and the researchers recorded the observed values in a separate log (Lee, 2019).";
        let boundary = Boundary {
            offset: source.find(", and ").unwrap(),
            kind: Kind::And,
        };
        assert_eq!(
            apply(source, &boundary).as_deref(),
            Some("The lab inspected each optical sensor before the calibration tests. And the researchers recorded the observed values in a separate log (Lee, 2019).")
        );
    }

    #[test]
    fn rejects_a_boundary_inside_a_quote_or_a_utf8_character() {
        let source = "The review states “these are notes, yet they document another timeline” in the margin.";
        let inside_quote = Boundary {
            offset: source.find(", yet ").unwrap(),
            kind: Kind::Yet,
        };
        let inside_character = Boundary {
            offset: source.find('“').unwrap() + 1,
            kind: Kind::Yet,
        };
        assert_eq!(apply(source, &inside_quote), None);
        assert_eq!(apply(source, &inside_character), None);
    }

    #[test]
    fn keeps_relative_antecedents_that_are_not_explicit_consequences() {
        let source = "The audit used four machines, which store a lot of data.";
        let boundary = Boundary {
            offset: source.find(", which ").unwrap(),
            kind: Kind::Consequence,
        };
        assert_eq!(apply(source, &boundary), None);
    }

    #[test]
    fn reports_an_unavailable_interpreter() {
        let directory = tempfile::tempdir().unwrap();
        let absent = directory
            .path()
            .join("unavailable executable")
            .into_os_string();
        assert!(run(&absent, "", b"[]", Instant::now() + TIMEOUT).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn terminates_a_blocked_interpreter() {
        // This is an optional runtime. A machine without Python still runs
        // the unavailable-interpreter coverage above.
        let python = OsString::from("python3");
        if Command::new(&python)
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_err()
        {
            return;
        }
        let started = Instant::now();
        let pending = vec![b'x'; 256 * 1024];
        let timeout = Duration::from_millis(350);
        assert!(run(
            &python,
            "import time; time.sleep(4)",
            &pending,
            started + timeout,
        )
        .is_err());
        assert!(started.elapsed() < Duration::from_secs(3));
    }
}
