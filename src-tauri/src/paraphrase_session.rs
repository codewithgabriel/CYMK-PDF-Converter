//! Local paragraph review. Only explicitly submitted edits reach DOCX export.
use crate::{
    docx::{DocxPackage, Exported, TextParagraph},
    paraphrase::{self, Glossary, SentenceReview, Similarity, StyleFinding, SuggestionKind},
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    path::Path,
    sync::{Arc, Mutex},
};

const MAX_PARAGRAPHS: usize = 15_000;
const MAX_DOCUMENT_TEXT: usize = 4 * 1024 * 1024;
const MAX_PARAGRAPH_TEXT: usize = 64 * 1024;

#[derive(Clone, Default)]
pub struct ParaphraseStudio(Arc<Mutex<Option<Arc<Session>>>>);

struct Session {
    id: String,
    package: DocxPackage,
    paragraphs: Vec<TextParagraph>,
    suggestions: Vec<Option<Suggestion>>,
    glossary: Glossary,
    terminology_review: Vec<bool>,
    index: BTreeMap<String, usize>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenedTextDocument {
    session_id: String,
    name: String,
    path: String,
    paragraphs: Vec<ReviewedParagraph>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParagraphPreview {
    base64: String,
    marker_prefix: String,
}

#[derive(Serialize)]
struct ReviewedParagraph {
    #[serde(flatten)]
    paragraph: TextParagraph,
    findings: Vec<StyleFinding>,
    #[serde(rename = "suggestionAvailable")]
    suggestion_available: bool,
    #[serde(rename = "suggestionKind", skip_serializing_if = "Option::is_none")]
    suggestion_kind: Option<SuggestionKind>,
}

#[derive(Clone, Serialize)]
pub struct Suggestion {
    text: String,
    similarity: Similarity,
    #[serde(rename = "sentenceReview")]
    sentence_review: Vec<SentenceReview>,
    #[serde(rename = "suggestionKind", skip_serializing_if = "Option::is_none")]
    suggestion_kind: Option<SuggestionKind>,
    #[serde(rename = "parserStatus", skip_serializing_if = "Option::is_none")]
    parser_status: Option<ParserStatus>,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
enum ParserStatus {
    Used,
    Unavailable,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParserBatch {
    suggestions: Vec<BatchSuggestion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    parser_status: Option<ParserStatus>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchSuggestion {
    paragraph_id: String,
    text: String,
    suggestion_kind: SuggestionKind,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParagraphEdit {
    pub paragraph_id: String,
    pub text: String,
}

impl ParaphraseStudio {
    pub fn open(&self, path: &Path) -> Result<OpenedTextDocument, String> {
        let package = DocxPackage::open_text(path)?;
        let mut paragraphs = package.text_paragraphs()?;
        if paragraphs.is_empty() {
            return Err("No text paragraphs were found in the document body.".into());
        }
        if paragraphs.len() > MAX_PARAGRAPHS
            || paragraphs.iter().map(|p| p.text.len()).sum::<usize>() > MAX_DOCUMENT_TEXT
        {
            return Err(
                "This document has too much text for one review. Open a shorter copy.".into(),
            );
        }
        for paragraph in &mut paragraphs {
            if paragraph.text.len() > MAX_PARAGRAPH_TEXT {
                paragraph.editable = false;
                paragraph.reason = Some("This paragraph is too long to edit.".into());
            }
        }
        let id = uuid::Uuid::new_v4().to_string();
        let index = paragraphs
            .iter()
            .enumerate()
            .map(|(position, p)| (p.id.clone(), position))
            .collect();
        let repeated = repeated_openings(&paragraphs);
        let terminology_review = terminology_review(&paragraphs);
        let glossary = Glossary::from_document(
            paragraphs
                .iter()
                .zip(&terminology_review)
                .filter(|(p, review)| **review && p.text.len() <= MAX_PARAGRAPH_TEXT)
                .map(|(p, _)| p.text.as_str()),
        );
        let mut suggestions: Vec<_> = paragraphs
            .iter()
            .zip(&terminology_review)
            .map(|(paragraph, review)| {
                local_suggestion(paragraph, true, review.then_some(&glossary))
            })
            .collect();
        let limited: BTreeMap<_, _> = paragraphs
            .iter()
            .enumerate()
            .filter(|(i, paragraph)| paragraph.format_limited && suggestions[*i].is_some())
            .map(|(i, paragraph)| (paragraph.id.as_str(), i))
            .collect();
        if !limited.is_empty() {
            let localized = package.select_text_suggestions(|id, supports| {
                let &i = limited.get(id)?;
                let draft = suggestions[i].as_ref()?;
                (!supports(&draft.text)).then(|| {
                    (
                        i,
                        localized_suggestion(
                            &paragraphs[i],
                            draft,
                            terminology_review[i].then_some(&glossary),
                            supports,
                        ),
                    )
                })
            })?;
            for (i, suggestion) in localized.into_values() {
                let original = &paragraphs[i].text;
                let full = suggestions[i].take().expect("candidate was checked");
                let mut suggestion = suggestion.unwrap_or_else(|| Suggestion {
                    text: original.clone(),
                    similarity: paraphrase::similarity(original, original),
                    suggestion_kind: None,
                    sentence_review: paraphrase::unchanged_sentences(original),
                    parser_status: None,
                });
                for (row, full_row) in suggestion
                    .sentence_review
                    .iter_mut()
                    .zip(full.sentence_review)
                {
                    if row.kind == "unchanged" && full_row.kind != "unchanged" {
                        row.mark_unchanged("format");
                    }
                }
                suggestions[i] = Some(suggestion);
            }
        }
        let reviewed = paragraphs
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let mut findings = if p.text.len() <= MAX_PARAGRAPH_TEXT {
                    paraphrase::analyze(&p.text)
                } else {
                    vec![]
                };
                if p.editable && terminology_review[i] {
                    findings.extend(paraphrase::terminology_findings(&p.text, &glossary));
                }
                if let Some(opener) = repeated.get(&i) {
                    findings.push(StyleFinding {
                        code: "repeated_paragraph_opening",
                        label: "Repeated paragraph opening",
                        message: "At least three paragraphs start with these same five words. Check whether the repetition is intentional.",
                        excerpts: vec![(*opener).to_owned()],
                    });
                }
                ReviewedParagraph {
                    paragraph: p.clone(),
                    findings,
                    suggestion_available: suggestions[i].as_ref().is_some_and(|item| item.suggestion_kind.is_some()),
                    suggestion_kind: suggestions[i].as_ref().and_then(|item| item.suggestion_kind),
                }
            })
            .collect();
        *self.0.lock().map_err(|_| "Text review is unavailable.")? = Some(Arc::new(Session {
            id: id.clone(),
            package,
            paragraphs,
            suggestions,
            glossary,
            terminology_review,
            index,
        }));
        Ok(OpenedTextDocument {
            session_id: id,
            name: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into(),
            path: path.to_string_lossy().into(),
            paragraphs: reviewed,
        })
    }

    fn session(&self, id: &str) -> Result<Arc<Session>, String> {
        self.0
            .lock()
            .map_err(|_| "Text review is unavailable.")?
            .as_ref()
            .filter(|session| session.id == id)
            .cloned()
            .ok_or("This document session has ended. Open the document again.".into())
    }

    pub fn preview(&self, session_id: &str) -> Result<ParagraphPreview, String> {
        let session = self.session(session_id)?;
        let (archive, marker_prefix) = session.package.paragraph_preview()?;
        Ok(ParagraphPreview {
            base64: STANDARD.encode(archive),
            marker_prefix,
        })
    }

    pub fn suggest(&self, session_id: &str, paragraph_id: &str) -> Result<Suggestion, String> {
        self.suggest_mode(session_id, paragraph_id, false)
    }

    pub fn suggest_mode(
        &self,
        session_id: &str,
        paragraph_id: &str,
        parser_assisted: bool,
    ) -> Result<Suggestion, String> {
        let session = self.session(session_id)?;
        session.editable(paragraph_id)?;
        let index = session.index[paragraph_id];
        let mut draft = session.baseline(index);
        if parser_assisted {
            let (status, mut drafts) = session.parser_drafts([index])?;
            draft = drafts.remove(&index).unwrap_or(draft);
            draft.parser_status = status;
        }
        Ok(draft)
    }

    pub fn suggest_all(
        &self,
        session_id: &str,
        exclude_paragraph_ids: &[String],
    ) -> Result<Vec<BatchSuggestion>, String> {
        let session = self.session(session_id)?;
        let excluded: HashSet<_> = exclude_paragraph_ids.iter().map(String::as_str).collect();
        Ok(session
            .paragraphs
            .iter()
            .zip(&session.suggestions)
            .filter_map(|(paragraph, suggestion)| {
                if !paragraph.editable || excluded.contains(paragraph.id.as_str()) {
                    return None;
                }
                let suggestion = suggestion.as_ref()?;
                Some(BatchSuggestion {
                    paragraph_id: paragraph.id.clone(),
                    text: suggestion.text.clone(),
                    suggestion_kind: suggestion.suggestion_kind?,
                })
            })
            .collect())
    }

    pub fn suggest_all_mode(
        &self,
        session_id: &str,
        exclude_paragraph_ids: &[String],
    ) -> Result<ParserBatch, String> {
        let session = self.session(session_id)?;
        let excluded: HashSet<_> = exclude_paragraph_ids.iter().map(String::as_str).collect();
        let indices: Vec<_> = session
            .paragraphs
            .iter()
            .enumerate()
            .filter_map(|(i, paragraph)| {
                (paragraph.editable && !excluded.contains(paragraph.id.as_str())).then_some(i)
            })
            .collect();
        let (parser_status, parser_drafts) = session.parser_drafts(indices.iter().copied())?;
        let suggestions = indices
            .into_iter()
            .filter_map(|i| {
                let draft = parser_drafts.get(&i).or(session.suggestions[i].as_ref())?;
                Some(BatchSuggestion {
                    paragraph_id: session.paragraphs[i].id.clone(),
                    text: draft.text.clone(),
                    suggestion_kind: draft.suggestion_kind?,
                })
            })
            .collect();
        Ok(ParserBatch {
            suggestions,
            parser_status,
        })
    }

    pub fn compare(
        &self,
        session_id: &str,
        paragraph_id: &str,
        text: &str,
    ) -> Result<Similarity, String> {
        let session = self.session(session_id)?;
        let paragraph = session.editable(paragraph_id)?;
        validate_draft(text)?;
        if paragraph.format_limited
            && text != paragraph.text
            && !session
                .package
                .filter_text_suggestions(&BTreeMap::from([(paragraph.id.clone(), text.into())]))?
                .contains(&paragraph.id)
        {
            return Err("Keep this edit inside one consistently formatted part of the paragraph. Changes across bold, italic, or other formatting boundaries are not applied.".into());
        }
        Ok(paraphrase::compare_text(
            &paragraph.text,
            text,
            session.terminology_review[session.index[paragraph_id]].then_some(&session.glossary),
        ))
    }

    pub fn export(
        &self,
        session_id: &str,
        output: &Path,
        edits: Vec<ParagraphEdit>,
    ) -> Result<Exported, String> {
        let session = self.session(session_id)?;
        if edits.len() > session.paragraphs.len()
            || edits.iter().map(|edit| edit.text.len()).sum::<usize>() > MAX_DOCUMENT_TEXT
        {
            return Err("Too many edits to export in one document.".into());
        }
        let mut replacements = BTreeMap::new();
        for edit in edits {
            let paragraph = session.editable(&edit.paragraph_id)?;
            validate_draft(&edit.text)?;
            if edit.text.trim().is_empty() || edit.text == paragraph.text {
                return Err("Accepted edits must contain changed, nonempty text.".into());
            }
            if replacements.insert(edit.paragraph_id, edit.text).is_some() {
                return Err("A paragraph was selected twice for export.".into());
            }
        }
        session.package.export_text(output, &replacements)
    }
}

fn local_suggestion(
    paragraph: &TextParagraph,
    allow_structure: bool,
    glossary: Option<&Glossary>,
) -> Option<Suggestion> {
    if !paragraph.editable {
        return None;
    }
    let (text, kind, review) = paraphrase::review_sentences(&paragraph.text, allow_structure);
    finalize_suggestion(&paragraph.text, text, kind, review, glossary)
}

fn finalize_suggestion(
    original: &str,
    mut text: String,
    mut suggestion_kind: Option<SuggestionKind>,
    mut sentence_review: Vec<SentenceReview>,
    glossary: Option<&Glossary>,
) -> Option<Suggestion> {
    if let Some(glossary) = glossary {
        paraphrase::refine_terminology(
            original,
            &mut text,
            &mut suggestion_kind,
            &mut sentence_review,
            glossary,
        );
    }
    if suggestion_kind.is_none()
        || text == original
        || text.trim().is_empty()
        || validate_draft(&text).is_err()
    {
        return None;
    }
    let similarity = paraphrase::compare_text(original, &text, glossary);
    similarity.protected_details_match.then_some(Suggestion {
        text,
        similarity,
        suggestion_kind,
        sentence_review,
        parser_status: None,
    })
}

fn localized_suggestion(
    paragraph: &TextParagraph,
    draft: &Suggestion,
    glossary: Option<&Glossary>,
    supports: &dyn Fn(&str) -> bool,
) -> Option<Suggestion> {
    paraphrase::fit_single_sentence(
        &paragraph.text,
        &draft.sentence_review,
        "structural",
        glossary,
        supports,
    )
    .map(|(text, sentence_review)| (text, sentence_review, SuggestionKind::Structural))
    .or_else(|| {
        let copyedit = local_suggestion(paragraph, false, glossary)?;
        if supports(&copyedit.text) {
            return Some((
                copyedit.text,
                copyedit.sentence_review,
                SuggestionKind::Copyedit,
            ));
        }
        paraphrase::fit_single_sentence(
            &paragraph.text,
            &copyedit.sentence_review,
            "copyedit",
            glossary,
            supports,
        )
        .map(|(text, sentence_review)| (text, sentence_review, SuggestionKind::Copyedit))
    })
    .map(|(text, sentence_review, kind)| Suggestion {
        similarity: paraphrase::compare_text(&paragraph.text, &text, glossary),
        text,
        suggestion_kind: Some(kind),
        sentence_review,
        parser_status: None,
    })
}

fn terminology_review(paragraphs: &[TextParagraph]) -> Vec<bool> {
    let mut bibliography = false;
    paragraphs
        .iter()
        .map(|paragraph| {
            let heading = paragraph.text.trim().trim_end_matches(':');
            let heading = heading
                .split_once('.')
                .filter(|(prefix, _)| {
                    prefix.len() == 1 && prefix.as_bytes()[0].is_ascii_uppercase()
                })
                .map_or(heading, |(_, heading)| heading.trim_start());
            let heading = heading.to_ascii_lowercase();
            match heading.as_str() {
                "reference" | "references" | "bibliography" | "works cited" => bibliography = true,
                "appendix" | "appendices" => bibliography = false,
                _ if heading.strip_prefix("appendix ").is_some_and(|suffix| {
                    suffix.len() == 1 && suffix.as_bytes()[0].is_ascii_alphanumeric()
                }) =>
                {
                    bibliography = false
                }
                _ => {}
            }
            !bibliography
        })
        .collect()
}

fn repeated_openings(paragraphs: &[TextParagraph]) -> BTreeMap<usize, &str> {
    let mut groups: BTreeMap<String, Vec<(usize, &str)>> = BTreeMap::new();
    for (i, paragraph) in paragraphs.iter().enumerate() {
        if !paragraph.editable || paragraph.text.len() > MAX_PARAGRAPH_TEXT {
            continue;
        }
        let text = paragraph.text.trim_start();
        if text.split_whitespace().take(16).count() < 16 {
            continue;
        }
        let mut key = Vec::new();
        let mut end = 0;
        // Only uninterrupted openings of ordinary words. A list number, quote,
        // abbreviation or punctuation before the fifth word breaks the pattern.
        for word in text.split_whitespace().take(5) {
            if !word.chars().all(|c| c.is_ascii_alphabetic() || c == '\'') {
                break;
            }
            end = word.as_ptr() as usize - text.as_ptr() as usize + word.len();
            key.push(word.to_ascii_lowercase());
        }
        if key.len() == 5 && end <= 100 {
            groups
                .entry(key.join(" "))
                .or_default()
                .push((i, &text[..end]));
        }
    }
    groups
        .into_values()
        .filter(|group| group.len() >= 3)
        .flatten()
        .collect()
}

impl Session {
    fn baseline(&self, index: usize) -> Suggestion {
        let original = &self.paragraphs[index].text;
        self.suggestions[index]
            .clone()
            .unwrap_or_else(|| Suggestion {
                text: original.clone(),
                similarity: paraphrase::similarity(original, original),
                suggestion_kind: None,
                sentence_review: paraphrase::unchanged_sentences(original),
                parser_status: None,
            })
    }

    fn parser_drafts(
        &self,
        indices: impl IntoIterator<Item = usize>,
    ) -> Result<(Option<ParserStatus>, BTreeMap<usize, Suggestion>), String> {
        let mut locations = Vec::new();
        let mut sentences = Vec::new();
        let mut bytes = 0;
        for index in indices {
            let original = &self.paragraphs[index].text;
            for (row, sentence) in paraphrase::unchanged_sentences(original)
                .into_iter()
                .enumerate()
            {
                if sentence.original.len() > 4096
                    || ![", which ", ", and ", ", but ", ", yet ", ", whereas "]
                        .iter()
                        .any(|separator| sentence.original.contains(separator))
                {
                    continue;
                }
                let length = sentence.original.len().saturating_mul(6) + 8;
                if locations.len() >= 3000 || bytes + length > 1024 * 1024 {
                    continue;
                }
                bytes += length;
                locations.push((index, row));
                sentences.push(sentence.original);
            }
        }
        if locations.is_empty() {
            return Ok((None, BTreeMap::new()));
        }
        let source: Vec<_> = sentences.iter().map(String::as_str).collect();
        let Ok(proposals) = paraphrase::parse_suggestions(&source) else {
            return Ok((Some(ParserStatus::Unavailable), BTreeMap::new()));
        };
        let mut reviews = BTreeMap::new();
        for ((index, row), revised) in locations.into_iter().zip(proposals) {
            if let Some(revised) = revised {
                let review = reviews.entry(index).or_insert_with(|| {
                    paraphrase::review_sentences(&self.paragraphs[index].text, true).2
                });
                let sentence = &mut review[row];
                sentence.revised = revised;
                sentence.kind = "structural";
                sentence.reason = None;
            }
        }
        let mut drafts: BTreeMap<_, _> = reviews
            .into_iter()
            .filter_map(|(index, sentence_review)| {
                let original = &self.paragraphs[index].text;
                let text = paraphrase::assemble_review(original, &sentence_review)?;
                finalize_suggestion(
                    original,
                    text,
                    Some(SuggestionKind::Structural),
                    sentence_review,
                    self.terminology_review[index].then_some(&self.glossary),
                )
                .map(|draft| (index, draft))
            })
            .collect();
        let mixed: BTreeMap<_, _> = drafts
            .iter()
            .filter(|(i, _)| self.paragraphs[**i].format_limited)
            .map(|(i, draft)| (self.paragraphs[*i].id.clone(), draft.text.clone()))
            .collect();
        let supported = self.package.filter_text_suggestions(&mixed)?;
        drafts.retain(|i, _| {
            let paragraph = &self.paragraphs[*i];
            !paragraph.format_limited || supported.contains(&paragraph.id)
        });
        Ok((Some(ParserStatus::Used), drafts))
    }

    fn editable(&self, id: &str) -> Result<&TextParagraph, String> {
        let paragraph = self
            .index
            .get(id)
            .map(|&i| &self.paragraphs[i])
            .ok_or("This paragraph is not in the current document.")?;
        if !paragraph.editable {
            return Err(paragraph
                .reason
                .clone()
                .unwrap_or_else(|| "This paragraph is read-only.".into()));
        }
        Ok(paragraph)
    }
}

fn validate_draft(text: &str) -> Result<(), String> {
    if text.len() > MAX_PARAGRAPH_TEXT {
        return Err("Keep the draft under 64 KB of text.".into());
    }
    if text
        .chars()
        .any(|c| c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}' | '\u{2028}' | '\u{2029}'))
    {
        return Err("Keep each draft to one paragraph without line breaks or tabs.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        io::{Cursor, Write},
    };
    use zip::{write::SimpleFileOptions, ZipWriter};

    #[test]
    fn document_repetition_requires_three_full_paragraphs_with_the_same_opening() {
        let make = |text: &str| TextParagraph {
            id: String::new(),
            text: text.into(),
            editable: true,
            reason: None,
            format_limited: false,
        };
        let mut paragraphs = vec![
            make("One way to prepare the work surface is to wipe it with a clean damp cloth before starting."),
            make("One way to prepare the equipment is to check the power switch and read the manufacturer's instructions first."),
            make("One way to prepare the workspace"),
            make("A different report may use technical terms and a formal style without sharing an opening with the other paragraphs."),
        ];
        assert!(repeated_openings(&paragraphs).is_empty());
        paragraphs.push(make("One way to prepare the notes is to read through the earlier steps and mark the items that still need attention."));
        assert_eq!(
            repeated_openings(&paragraphs),
            BTreeMap::from([
                (0, "One way to prepare the"),
                (1, "One way to prepare the"),
                (4, "One way to prepare the")
            ]),
        );
    }

    #[test]
    fn local_review_exports_only_explicit_edits_for_the_current_session() {
        let folder = tempfile::tempdir().unwrap();
        let source = folder.path().join("original.docx");
        let output = folder.path().join("reviewed.docx");
        let mut zip = ZipWriter::new(Cursor::new(vec![]));
        zip.start_file("[Content_Types].xml", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#).unwrap();
        zip.start_file("word/document.xml", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>Furthermore, regular exercise helps reduce stress.</w:t></w:r></w:p><w:p><w:r><w:t>It is important to note that the program has 12 sessions.</w:t></w:r></w:p></w:body></w:document>"#).unwrap();
        let original = zip.finish().unwrap().into_inner();
        fs::write(&source, &original).unwrap();

        let studio = ParaphraseStudio::default();
        let opened = studio.open(&source).unwrap();
        let first = &opened.paragraphs[0].paragraph;
        let second = &opened.paragraphs[1].paragraph;
        assert!(!opened.paragraphs[0].findings.is_empty());
        assert!(opened.paragraphs[0].suggestion_available);
        assert_ne!(
            studio.suggest(&opened.session_id, &first.id).unwrap().text,
            first.text
        );
        assert!(!opened.paragraphs[1].suggestion_available);
        assert_eq!(
            studio.suggest(&opened.session_id, &second.id).unwrap().text,
            second.text
        );
        let batch = studio.suggest_all(&opened.session_id, &[]).unwrap();
        assert_eq!(batch.len(), 1);
        assert_eq!(batch[0].paragraph_id, first.id);
        assert_eq!(
            batch[0].text,
            studio.suggest(&opened.session_id, &first.id).unwrap().text
        );
        assert!(studio
            .suggest_all(&opened.session_id, &[first.id.clone()])
            .unwrap()
            .is_empty());
        assert!(studio.suggest_all("stale", &[]).is_err());
        let edits = || {
            vec![ParagraphEdit {
                paragraph_id: first.id.clone(),
                text: "Regular exercise also helps reduce stress.".into(),
            }]
        };
        assert!(studio.export("stale", &output, edits()).is_err());
        assert!(!output.exists());
        assert!(studio
            .compare(&opened.session_id, &first.id, "A draft\nwith a line break")
            .is_err());
        assert_eq!(
            studio
                .export(&opened.session_id, &output, edits())
                .unwrap()
                .replacements,
            1
        );
        let saved = DocxPackage::open_text(&output)
            .unwrap()
            .text_paragraphs()
            .unwrap();
        assert_eq!(saved[0].text, edits()[0].text);
        assert_eq!(saved[1].text, second.text);
        assert_eq!(fs::read(&source).unwrap(), original);
    }

    #[test]
    fn terminology_edits_keep_the_source_sentence_mapping() {
        let first = "The APG contains 42 examples.";
        let second = "The APG explains concept drift.";
        let paragraph = TextParagraph {
            id: "paragraph-1".into(),
            text: format!("{first}  {second}"),
            editable: true,
            format_limited: false,
            reason: None,
        };
        let glossary = Glossary::from_document(["The archived practice guide (APG) is available."]);
        let draft = local_suggestion(&paragraph, true, Some(&glossary)).unwrap();
        assert_eq!(draft.sentence_review[0].original, first);
        assert_eq!(draft.sentence_review[1].original, second);
        assert_eq!(draft.sentence_review[0].kind, "copyedit");
        assert_eq!(draft.sentence_review[1].kind, "copyedit");
        assert!(draft
            .text
            .starts_with("The archived practice guide (APG) contains 42 examples.  The APG "));
        assert!(draft.text.contains("concept drift"));
        assert!(draft.similarity.protected_details_match);
        assert_eq!(draft.text.matches("(APG)").count(), 1);
        let changed_figure = draft.text.replace("42", "43");
        assert!(
            !paraphrase::compare_text(&paragraph.text, &changed_figure, Some(&glossary))
                .protected_details_match
        );
    }

    #[test]
    fn keeps_one_structural_edit_when_the_full_draft_crosses_word_styles() {
        let first = "The survey consists of three stages.";
        let second = "The study consists of five phases.";
        let paragraph = TextParagraph {
            id: "paragraph-1".into(),
            text: format!("{first}  {second}"),
            editable: true,
            format_limited: true,
            reason: None,
        };
        let draft = local_suggestion(&paragraph, true, None).unwrap();
        assert_eq!(
            draft
                .sentence_review
                .iter()
                .map(|row| row.kind)
                .collect::<Vec<_>>(),
            ["structural", "structural"]
        );
        let saved = localized_suggestion(&paragraph, &draft, None, &|candidate| {
            candidate.starts_with(first)
        })
        .unwrap();
        assert_eq!(
            saved.text,
            format!("{first}  Five phases make up the study.")
        );
        assert_eq!(saved.sentence_review[0].kind, "unchanged");
        assert_eq!(saved.sentence_review[0].reason, Some("format"));
        assert_eq!(saved.sentence_review[1].kind, "structural");
    }
}
