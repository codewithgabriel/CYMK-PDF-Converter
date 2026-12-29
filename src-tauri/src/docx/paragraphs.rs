//! Only regular Word paragraph text is editable. Leave layout, runs, styles,
//! relationships, and all unrelated package members untouched.
use super::{
    escape_xml, parse, part_bytes, remove_external_relationships, rewrite_archive, save_export,
    xml, DocxPackage, Exported, MAX_XML, W,
};
use roxmltree::{Document, Node};
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashSet},
    fmt::Write,
    io::Cursor,
    ops::Range,
    path::Path,
};
use zip::ZipArchive;

const DOCUMENT: &str = "word/document.xml";
const XML: &str = "http://www.w3.org/XML/1998/namespace";
const MAX_PARAGRAPH_TEXT: usize = 64 * 1024;
const MAX_TOTAL_REPLACEMENT_TEXT: usize = 4 * 1024 * 1024;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextParagraph {
    pub id: String,
    pub text: String,
    pub editable: bool,
    pub format_limited: bool,
    pub reason: Option<String>,
}

struct Paragraph<'a, 'input> {
    info: TextParagraph,
    node: Node<'a, 'input>,
    runs: Vec<Node<'a, 'input>>,
    style_groups: Vec<Range<usize>>,
}

impl DocxPackage {
    pub fn text_paragraphs(&self) -> Result<Vec<TextParagraph>, String> {
        let mut archive = self.text_archive()?;
        let protected = has_edit_protection(&mut archive)?;
        let bytes = part_bytes(&mut archive, DOCUMENT)?;
        let source = xml(&bytes)?;
        Ok(read_paragraphs(&parse(source)?, source, protected)?
            .into_iter()
            .map(|p| p.info)
            .collect())
    }

    /// Return a disposable copy for the page viewer. The marker name is
    /// `marker_prefix + TextParagraph::id`, even when paragraph text repeats.
    pub fn paragraph_preview(&self) -> Result<(Vec<u8>, String), String> {
        let mut archive = self.text_archive()?;
        let bytes = part_bytes(&mut archive, DOCUMENT)?;
        let source = xml(&bytes)?;
        let doc = parse(source)?;
        // Marker placement does not depend on whether the paragraph is editable.
        let paragraphs = read_paragraphs(&doc, source, false)?;
        let prefix = format!("inkwellp{}-", uuid::Uuid::new_v4().simple());
        let mut occupied: HashSet<_> = doc
            .descendants()
            .filter(|n| word_tag(*n, &["bookmarkStart", "bookmarkEnd"]))
            .filter_map(|n| n.attribute((W, "id"))?.parse::<u64>().ok())
            .collect();
        let mut bookmark_id = 0;
        let mut updated = String::with_capacity(source.len());
        let mut end = 0;
        for paragraph in paragraphs {
            let Some(first_child) = paragraph
                .node
                .children()
                .find(|n| n.is_element() && !word_tag(*n, &["pPr"]))
            else {
                continue;
            };
            let offset = first_child.range().start;
            let unchanged = source
                .get(end..offset)
                .ok_or("Could not map the Word paragraphs for preview.")?;
            while !occupied.insert(bookmark_id) {
                bookmark_id += 1;
            }
            updated.push_str(unchanged);
            // A zero-width bookmark does not replace text or run formatting,
            // and docx-preview renders its name as an HTML span ID.
            write!(
                updated,
                "<w:bookmarkStart xmlns:w=\"{W}\" w:id=\"{bookmark_id}\" w:name=\"{prefix}{}\"/><w:bookmarkEnd xmlns:w=\"{W}\" w:id=\"{bookmark_id}\"/>",
                paragraph.info.id
            )
            .expect("writing to a String cannot fail");
            end = offset;
        }
        updated.push_str(&source[end..]);
        let mut modified = BTreeMap::from([(DOCUMENT.into(), updated.into_bytes())]);
        remove_external_relationships(&mut archive, &mut modified)?;
        Ok((rewrite_archive(archive, modified)?, prefix))
    }

    pub fn export_text(
        &self,
        path: &Path,
        edits: &BTreeMap<String, String>,
    ) -> Result<Exported, String> {
        self.validate_export_path(path)?;
        if edits.is_empty() {
            return save_export(path, &self.bytes, 0);
        }
        if edits
            .values()
            .try_fold(0usize, |total, text| total.checked_add(text.len()))
            .is_none_or(|total| total > MAX_TOTAL_REPLACEMENT_TEXT)
        {
            return Err("Too much revised text to save at once.".into());
        }

        let mut archive = self.text_archive()?;
        let protected = has_edit_protection(&mut archive)?;
        let bytes = part_bytes(&mut archive, DOCUMENT)?;
        let source = xml(&bytes)?;
        let doc = parse(source)?;
        let paragraphs = read_paragraphs(&doc, source, protected)?;
        let by_id: BTreeMap<_, _> = paragraphs.iter().map(|p| (p.info.id.as_str(), p)).collect();
        let mut patches = Vec::new();
        for (id, revised) in edits {
            let paragraph = by_id
                .get(id.as_str())
                .ok_or("An edited paragraph does not belong to this document.")?;
            if let Some(reason) = &paragraph.info.reason {
                return Err(reason.clone());
            }
            validate_replacement(revised)?;
            if &paragraph.info.text == revised {
                return Err("An accepted paragraph must contain changed text.".into());
            }
            if paragraph.info.format_limited {
                let (range, replacement) = paragraph.localized_change(revised).ok_or(
                    "Keep edits to one continuous text style in this paragraph so its original formatting stays intact.",
                )?;
                patch_localized(source, &paragraph.runs, range, replacement, &mut patches)?;
            } else {
                patch_runs(source, &paragraph.runs, revised, &mut patches)?;
            }
        }

        // Apply disjoint byte patches in one pass. Repeated replace_range calls
        // would copy the tail of the whole XML part for every edited run.
        patches.sort_by_key(|(range, _)| range.start);
        let mut updated = String::with_capacity(source.len());
        let mut end = 0;
        for (range, replacement) in patches {
            let gap = range
                .start
                .checked_sub(end)
                .ok_or("Overlapping Word text edits.")?;
            let next_len = updated.len() + gap + replacement.len();
            if next_len > MAX_XML {
                return Err("The revised Word document XML exceeds the 12 MB limit.".into());
            }
            updated.push_str(&source[end..range.start]);
            updated.push_str(&replacement);
            end = range.end;
        }
        if updated.len() + (source.len() - end) > MAX_XML {
            return Err("The revised Word document XML exceeds the 12 MB limit.".into());
        }
        updated.push_str(&source[end..]);
        parse(&updated)?;
        let output = rewrite_archive(
            archive,
            BTreeMap::from([(DOCUMENT.into(), updated.into_bytes())]),
        )?;
        save_export(path, &output, edits.len())
    }

    pub fn filter_text_suggestions(
        &self,
        candidates: &BTreeMap<String, String>,
    ) -> Result<HashSet<String>, String> {
        if candidates.is_empty() {
            return Ok(HashSet::new());
        }
        Ok(self
            .select_text_suggestions(|id, supports| {
                candidates
                    .get(id)
                    .filter(|candidate| supports(candidate))
                    .map(|_| ())
            })?
            .into_keys()
            .collect())
    }

    pub(crate) fn select_text_suggestions<T>(
        &self,
        mut select: impl FnMut(&str, &dyn Fn(&str) -> bool) -> Option<T>,
    ) -> Result<BTreeMap<String, T>, String> {
        let mut archive = self.text_archive()?;
        let protected = has_edit_protection(&mut archive)?;
        let bytes = part_bytes(&mut archive, DOCUMENT)?;
        let source = xml(&bytes)?;
        Ok(read_paragraphs(&parse(source)?, source, protected)?
            .into_iter()
            .filter_map(|paragraph| {
                if !paragraph.info.editable {
                    return None;
                }
                let supports = |candidate: &str| {
                    candidate != paragraph.info.text
                        && validate_replacement(candidate).is_ok()
                        && (!paragraph.info.format_limited
                            || paragraph.localized_change(candidate).is_some())
                };
                select(&paragraph.info.id, &supports).map(|value| (paragraph.info.id, value))
            })
            .collect())
    }

    fn text_archive(&self) -> Result<ZipArchive<Cursor<&[u8]>>, String> {
        ZipArchive::new(Cursor::new(self.bytes.as_slice()))
            .map_err(|_| "Invalid document.".to_string())
    }
}

fn has_edit_protection(archive: &mut ZipArchive<Cursor<&[u8]>>) -> Result<bool, String> {
    if !archive.file_names().any(|name| name == "word/settings.xml") {
        return Ok(false);
    }
    let bytes = part_bytes(archive, "word/settings.xml")?;
    let settings = parse(xml(&bytes)?)?;
    Ok(settings.descendants().any(|n| {
        n.has_tag_name((W, "documentProtection"))
            && matches!(n.attribute((W, "enforcement")), Some("1" | "true" | "on"))
    }))
}

fn read_paragraphs<'a, 'input: 'a>(
    doc: &'a Document<'input>,
    source: &str,
    protected: bool,
) -> Result<Vec<Paragraph<'a, 'input>>, String> {
    let body = doc
        .root_element()
        .children()
        .find(|n| n.has_tag_name((W, "body")))
        .ok_or("This document has no Word body.")?;
    let mut result = Vec::new();
    let mut field_depth: usize = 0;
    for (i, paragraph) in body
        .descendants()
        .filter(|n| n.has_tag_name((W, "p")))
        .enumerate()
    {
        // A drawing can embed its own paragraphs. Do not flatten those into
        // the outer paragraph or treat their field markers as body fields.
        if paragraph
            .ancestors()
            .filter(|n| *n != paragraph)
            .any(|n| word_tag(n, &["p", "del", "moveFrom"]))
        {
            continue;
        }

        let simple_container = paragraph
            .ancestors()
            .filter(|n| *n != paragraph)
            .take_while(|n| *n != body)
            .all(|n| word_tag(n, &["tbl", "tr", "tc"]));
        let simple_children = paragraph
            .children()
            .filter(Node::is_element)
            .all(|n| word_tag(n, &["pPr", "r", "proofErr"]));
        let mut contains_field = field_depth != 0;
        let mut text = String::new();
        for n in paragraph.descendants().filter(|n| {
            word_tag(
                *n,
                &[
                    "t",
                    "tab",
                    "br",
                    "cr",
                    "noBreakHyphen",
                    "softHyphen",
                    "fldChar",
                ],
            )
        }) {
            if !n
                .ancestors()
                .filter(|ancestor| *ancestor != n)
                .take_while(|ancestor| *ancestor != paragraph)
                .all(|ancestor| !word_tag(ancestor, &["p", "del", "moveFrom"]))
            {
                continue;
            }
            match n.tag_name().name() {
                "t" => append_text(n, &mut text),
                "tab" => text.push('\t'),
                "br" | "cr" => text.push('\n'),
                "noBreakHyphen" => text.push('\u{2011}'),
                "softHyphen" => text.push('\u{00ad}'),
                "fldChar" => {
                    contains_field = true;
                    match n.attribute((W, "fldCharType")) {
                        Some("begin") => field_depth = field_depth.saturating_add(1),
                        Some("end") => field_depth = field_depth.saturating_sub(1),
                        _ => {}
                    }
                }
                _ => unreachable!(),
            }
        }
        if text.trim().is_empty() {
            continue;
        }

        let mut runs = Vec::new();
        let mut current_style = None;
        let mut style_groups: Vec<Range<usize>> = Vec::new();
        let mut text_offset = 0;
        let mut unusual_run = false;
        for run in paragraph.children().filter(|n| n.has_tag_name((W, "r"))) {
            let style = run
                .children()
                .find(|n| n.has_tag_name((W, "rPr")))
                .filter(|n| n.children().any(|c| c.is_element()) || n.attributes().len() > 0);
            if !run
                .children()
                .filter(Node::is_element)
                .all(|n| word_tag(n, &["t", "rPr"]))
                || style.is_some_and(|n| {
                    n.children()
                        .any(|c| word_tag(c, &["rPrChange", "vanish", "webHidden"]))
                })
            {
                unusual_run = true;
            }
            for t in run.children().filter(|n| n.has_tag_name((W, "t"))) {
                if t.children().any(|n| !n.is_text()) {
                    unusual_run = true;
                }
                if let Some(content) = t.text().filter(|s| !s.is_empty()) {
                    let end = text_offset + content.len();
                    if !runs.is_empty() && same_style(source, current_style, style) {
                        style_groups
                            .last_mut()
                            .expect("there is a preceding run")
                            .end = end;
                    } else {
                        style_groups.push(text_offset..end);
                        current_style = style;
                    }
                    text_offset = end;
                    runs.push(t);
                }
            }
        }
        let reason = if protected {
            Some("Word editing restrictions are enabled for this document.")
        } else if contains_field {
            Some("This paragraph is part of a Word field and will stay unchanged.")
        } else if !simple_container || !simple_children || unusual_run || runs.is_empty() {
            Some("This paragraph includes Word features such as links, breaks, comments, or tracked changes that will stay unchanged.")
        } else if text.len() > MAX_PARAGRAPH_TEXT || text.chars().any(invalid_character) {
            Some(
                "This paragraph is too long or contains special controls that must stay unchanged.",
            )
        } else {
            None
        };
        result.push(Paragraph {
            info: TextParagraph {
                id: format!("paragraph-{}", i + 1),
                text,
                editable: reason.is_none(),
                format_limited: reason.is_none() && style_groups.len() > 1,
                reason: reason.map(str::to_string),
            },
            node: paragraph,
            runs,
            style_groups,
        });
    }
    Ok(result)
}

impl Paragraph<'_, '_> {
    fn localized_change<'a>(&self, revised: &'a str) -> Option<(Range<usize>, &'a str)> {
        let original = &self.info.text;
        if original == revised || self.style_groups.last()?.end != original.len() {
            return None;
        }
        let prefix = common_prefix(original, revised);
        let suffix = common_suffix(&original[prefix..], &revised[prefix..]);
        let change = prefix..original.len() - suffix;
        // Repeated characters can make a change fit at more than one offset.
        // Consider both extremes and reject if they touch different styles.
        let last_common_suffix = common_suffix(original, revised);
        let earliest_start = common_prefix(
            &original[..original.len() - last_common_suffix],
            &revised[..revised.len() - last_common_suffix],
        );
        if change.is_empty()
            && self
                .style_groups
                .iter()
                .skip(1)
                .any(|group| (earliest_start..=change.start).contains(&group.start))
        {
            return None;
        }
        let groups = self
            .style_groups
            .iter()
            .filter(|group| group.start <= earliest_start && change.end <= group.end)
            .count();
        (groups == 1).then_some((change, &revised[prefix..revised.len() - suffix]))
    }
}

fn common_prefix(a: &str, b: &str) -> usize {
    a.chars()
        .zip(b.chars())
        .take_while(|(a, b)| a == b)
        .map(|(c, _)| c.len_utf8())
        .sum()
}

fn common_suffix(a: &str, b: &str) -> usize {
    a.chars()
        .rev()
        .zip(b.chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(c, _)| c.len_utf8())
        .sum()
}

fn word_tag(node: Node<'_, '_>, names: &[&str]) -> bool {
    node.is_element()
        && node.tag_name().namespace() == Some(W)
        && names.contains(&node.tag_name().name())
}

fn append_text(node: Node<'_, '_>, buffer: &mut String) {
    for text in node
        .children()
        .filter(Node::is_text)
        .filter_map(|n| n.text())
    {
        buffer.push_str(text);
    }
}

fn same_style(source: &str, left: Option<Node<'_, '_>>, right: Option<Node<'_, '_>>) -> bool {
    match (left, right) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            if source[a.range()] == source[b.range()]
                && a.namespaces().count() == b.namespaces().count()
                && a.namespaces().all(|left| {
                    b.namespaces()
                        .any(|right| left.name() == right.name() && left.uri() == right.uri())
                })
            {
                return true;
            }
            // Compare common flat run properties by expanded names and values.
            // If extension markup is more complex, require an exact byte match.
            let ac = a.children().filter(Node::is_element);
            let bc = b.children().filter(Node::is_element);
            same_attributes(a, b)
                && ac.clone().count() == bc.clone().count()
                && ac.zip(bc).all(|(a, b)| {
                    a.tag_name().name() == b.tag_name().name()
                        && a.tag_name().namespace() == b.tag_name().namespace()
                        && same_attributes(a, b)
                        && a.children()
                            .all(|n| n.is_text() && n.text().unwrap_or("").trim().is_empty())
                        && b.children()
                            .all(|n| n.is_text() && n.text().unwrap_or("").trim().is_empty())
                })
        }
        _ => false,
    }
}

fn same_attributes(left: Node<'_, '_>, right: Node<'_, '_>) -> bool {
    left.attributes().len() == right.attributes().len()
        && left.attributes().all(|a| {
            right.attributes().any(|b| {
                a.namespace() == b.namespace() && a.name() == b.name() && a.value() == b.value()
            })
        })
}

fn invalid_character(c: char) -> bool {
    c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}' | '\u{2028}' | '\u{2029}')
}

fn validate_replacement(text: &str) -> Result<(), String> {
    if text.trim().is_empty() || text.len() > MAX_PARAGRAPH_TEXT {
        return Err("Keep each edited paragraph nonempty and under 64 KB.".into());
    }
    if text.chars().any(invalid_character) {
        return Err("Keep each edited paragraph to one line without tabs or controls.".into());
    }
    Ok(())
}

fn patch_runs(
    source: &str,
    runs: &[Node<'_, '_>],
    revised: &str,
    patches: &mut Vec<(Range<usize>, String)>,
) -> Result<(), String> {
    // Word often splits a single style into many runs for revision IDs and
    // proofing. Keep the nodes and properties, and write the new text to the
    // first equivalent run so we don't introduce new intra-word breaks.
    for (i, run) in runs.iter().enumerate() {
        let text = if i == 0 { revised } else { "" };
        patch_run(source, *run, text, patches)?;
    }
    Ok(())
}

fn patch_localized(
    source: &str,
    runs: &[Node<'_, '_>],
    change: Range<usize>,
    replacement: &str,
    patches: &mut Vec<(Range<usize>, String)>,
) -> Result<(), String> {
    let mut offset = 0;
    let mut wrote = false;
    for (i, run) in runs.iter().enumerate() {
        let old = run.text().ok_or("Invalid Word text element.")?;
        let end = offset + old.len();
        let (start, stop) = if change.is_empty()
            && change.start >= offset
            && (change.start < end || (change.start == end && i + 1 == runs.len()))
        {
            (change.start, change.start)
        } else if change.start < end && offset < change.end {
            (change.start.max(offset), change.end.min(end))
        } else {
            offset = end;
            continue;
        };
        let inserted = if wrote { "" } else { replacement };
        let content = format!(
            "{}{inserted}{}",
            &old[..start - offset],
            &old[stop - offset..]
        );
        patch_run(source, *run, &content, patches)?;
        offset = end;
        wrote = true;
    }
    wrote
        .then_some(())
        .ok_or_else(|| "Could not map the changed text to its original Word style.".into())
}

fn patch_run(
    source: &str,
    run: Node<'_, '_>,
    text: &str,
    patches: &mut Vec<(Range<usize>, String)>,
) -> Result<(), String> {
    let range = run.range();
    let raw = &source[range.clone()];
    let start = start_tag_end(raw).ok_or("Invalid Word text element.")?;
    let end = raw.rfind("</").ok_or("Invalid Word text element.")?;
    let mut opening = raw[..start].to_string();
    if text.starts_with(' ') || text.ends_with(' ') {
        let space = run
            .attributes()
            .find(|a| a.namespace() == Some(XML) && a.name() == "space");
        if let Some(attr) = space {
            if attr.value() != "preserve" {
                let attr = attr.range();
                opening.replace_range(
                    attr.start - range.start..attr.end - range.start,
                    "xml:space=\"preserve\"",
                );
            }
        } else {
            opening.insert_str(start - 1, " xml:space=\"preserve\"");
        }
    }
    let content = escape_xml(text);
    patches.push((range, format!("{opening}{content}{}", &raw[end..])));
    Ok(())
}

fn start_tag_end(raw: &str) -> Option<usize> {
    let mut quoted = None;
    for (index, c) in raw.char_indices() {
        if let Some(active) = quoted {
            if c == active {
                quoted = None;
            }
        } else if matches!(c, '\'' | '"') {
            quoted = Some(c);
        } else if c == '>' {
            return Some(index + 1);
        }
    }
    None
}
