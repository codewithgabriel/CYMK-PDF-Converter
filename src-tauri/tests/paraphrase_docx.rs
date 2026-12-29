use inkwell::docx::DocxPackage;
use std::{
    collections::BTreeMap,
    fs,
    io::{Cursor, Read, Write},
};
use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

const WORD: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const DOC: &str = "word/document.xml";

fn fixture(body: &str, restricted: bool) -> Vec<u8> {
    let doc = format!(
        r#"<w:document xmlns:w="{WORD}" xmlns:x="{WORD}" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:body>{body}</w:body></w:document>"#
    );
    let styles = format!(
        r#"<w:styles xmlns:w="{WORD}"><w:style w:type="paragraph" w:styleId="Body"><w:name w:val="Body"/><w:rPr><w:sz w:val="24"/></w:rPr></w:style></w:styles>"#
    );
    let settings = if restricted {
        format!(
            r#"<w:settings xmlns:w="{WORD}"><w:documentProtection w:edit="readOnly" w:enforcement="true"/></w:settings>"#
        )
    } else {
        format!(r#"<w:settings xmlns:w="{WORD}"/>"#)
    };
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in [
        ("[Content_Types].xml", b"<Types/>".as_slice()),
        (DOC, doc.as_bytes()),
        ("word/styles.xml", styles.as_bytes()),
        ("word/settings.xml", settings.as_bytes()),
        ("word/media/original.png", b"fixture media".as_slice()),
        (
            "word/_rels/document.xml.rels",
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="external" Target="https://example.invalid/never-load" TargetMode="External"/><Relationship Id="local" Target="media/original.png"/></Relationships>"#.as_slice(),
        ),
        (
            "customXml/item1.xml",
            b"<other>Copy unchanged</other>".as_slice(),
        ),
    ] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn entries(data: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let mut zip = ZipArchive::new(Cursor::new(data)).unwrap();
    (0..zip.len())
        .map(|index| {
            let mut entry = zip.by_index(index).unwrap();
            let name = entry.name().to_owned();
            let mut data = Vec::new();
            entry.read_to_end(&mut data).unwrap();
            (name, data)
        })
        .collect()
}

#[test]
fn preview_maps_duplicate_text_by_paragraph_id_and_leaves_real_docx_untouched() {
    let body = r#"<w:p/><w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:bookmarkStart w:id="0" w:name="ExistingBookmark"/><w:r><w:t>Repeated text.</w:t></w:r><w:bookmarkEnd w:id="0"/></w:p><w:tbl><w:tr><w:tc><w:p><w:r><w:t>Repeated text.</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#;
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("original.docx");
    let output = dir.path().join("edited.docx");
    let original = fixture(body, false);
    fs::write(&source, &original).unwrap();
    let doc = DocxPackage::open_text(&source).unwrap();
    let paragraphs = doc.text_paragraphs().unwrap();
    assert_eq!(paragraphs[0].text, paragraphs[1].text);
    assert_eq!(paragraphs[0].id, "paragraph-2");
    assert_eq!(paragraphs[1].id, "paragraph-3");
    assert!(
        !paragraphs[0].editable,
        "marker mapping includes read-only text"
    );
    assert!(paragraphs[1].editable);

    let (preview, prefix) = doc.paragraph_preview().unwrap();
    let (_, next_prefix) = doc.paragraph_preview().unwrap();
    assert_ne!(prefix, next_prefix);
    let preview_parts = entries(&preview);
    let preview_doc =
        roxmltree::Document::parse(std::str::from_utf8(&preview_parts[DOC]).unwrap()).unwrap();
    let bookmarks: Vec<_> = preview_doc
        .descendants()
        .filter(|node| node.has_tag_name((WORD, "bookmarkStart")))
        .collect();
    assert_eq!(bookmarks.len(), 3);
    for (index, expected) in [(0, &paragraphs[0]), (2, &paragraphs[1])] {
        let bookmark = bookmarks[index];
        assert_eq!(
            bookmark.attribute((WORD, "name")).unwrap(),
            format!("{prefix}{}", expected.id)
        );
        assert_ne!(bookmark.attribute((WORD, "id")), Some("0"));
        let paragraph = bookmark.parent().unwrap();
        assert!(paragraph.has_tag_name((WORD, "p")));
        let nearby_text = paragraph
            .descendants()
            .find(|n| n.has_tag_name((WORD, "t")))
            .unwrap();
        assert_eq!(nearby_text.text().unwrap(), expected.text);
        if index == 0 {
            assert!(bookmark
                .prev_sibling_element()
                .unwrap()
                .has_tag_name((WORD, "pPr")));
        }
    }
    assert_eq!(
        bookmarks[1].attribute((WORD, "name")),
        Some("ExistingBookmark")
    );
    let rels = std::str::from_utf8(&preview_parts["word/_rels/document.xml.rels"]).unwrap();
    assert!(!rels.contains("example.invalid"));
    assert!(rels.contains("media/original.png"));
    assert_eq!(preview_parts["word/media/original.png"], b"fixture media");

    doc.export_text(
        &output,
        &BTreeMap::from([(paragraphs[1].id.clone(), "Revised text.".into())]),
    )
    .unwrap();
    let export_parts = entries(&fs::read(&output).unwrap());
    let original_parts = entries(&original);
    assert_eq!(
        export_parts["word/_rels/document.xml.rels"],
        original_parts["word/_rels/document.xml.rels"]
    );
    assert!(!std::str::from_utf8(&export_parts[DOC])
        .unwrap()
        .contains(&prefix));
    assert_eq!(fs::read(&source).unwrap(), original);
}

#[test]
fn changes_only_accepted_text_and_retains_word_formatting() {
    let body = r#"<w:p/><w:p><w:pPr><w:pStyle w:val="Body"/><w:jc w:val="center"/><w:spacing w:after="120"/></w:pPr><w:r w:rsidR="11111111"><w:rPr><w:rFonts w:ascii="Georgia" w:hAnsi="Georgia"/><w:b/></w:rPr><w:t xml:space="preserve">It is </w:t></w:r><w:r w:rsidR="22222222"><x:rPr><x:rFonts x:hAnsi="Georgia" x:ascii="Georgia"/><x:b/></x:rPr><w:t>useful &amp; simple.</w:t></w:r></w:p><w:tbl><w:tblPr><w:tblW w:w="3000" w:type="dxa"/></w:tblPr><w:tr><w:tc><w:p><w:r><w:t>Table paragraph.</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p><w:r><w:t>Never edit this.</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1200" w:bottom="1200" w:left="1000" w:right="1000"/></w:sectPr>"#;
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path().join("original.docx");
    let output = folder.path().join("reviewed.docx");
    let original = fixture(body, false);
    fs::write(&source, &original).unwrap();
    let package = DocxPackage::open_text(&source).unwrap();
    let paragraphs = package.text_paragraphs().unwrap();
    assert_eq!(paragraphs.len(), 3);
    assert_eq!(paragraphs[0].id, "paragraph-2");
    assert_eq!(paragraphs[0].text, "It is useful & simple.");
    assert!(paragraphs.iter().all(|p| p.editable));

    let revised = " It's simple & <useful>. 😃 ";
    let edited = package
        .export_text(
            &output,
            &BTreeMap::from([
                (paragraphs[0].id.clone(), revised.into()),
                (paragraphs[1].id.clone(), "A new table paragraph. ".into()),
            ]),
        )
        .unwrap();
    assert_eq!(edited.replacements, 2);
    assert_eq!(fs::read(&source).unwrap(), original);
    let saved = fs::read(&output).unwrap();
    let saved_parts = entries(&saved);
    let original_parts = entries(&original);
    for (name, bytes) in &original_parts {
        if name != DOC {
            assert_eq!(saved_parts[name], *bytes, "changed ZIP part {name}");
        }
    }
    let expected = std::str::from_utf8(&original_parts[DOC])
        .unwrap()
        .replace(
            "It is </w:t>",
            " It's simple &amp; &lt;useful&gt;. 😃 </w:t>",
        )
        .replace("useful &amp; simple.</w:t>", "</w:t>")
        .replace(
            "<w:t>Table paragraph.</w:t>",
            "<w:t xml:space=\"preserve\">A new table paragraph. </w:t>",
        );
    assert_eq!(std::str::from_utf8(&saved_parts[DOC]).unwrap(), expected);
    let reopened = DocxPackage::open_text(&output)
        .unwrap()
        .text_paragraphs()
        .unwrap();
    assert_eq!(reopened[0].text, revised);
    assert_eq!(reopened[1].text, "A new table paragraph. ");
    assert_eq!(reopened[2].text, "Never edit this.");
}

#[test]
fn allows_localized_mixed_style_revisions_and_locks_complex_word_elements() {
    let body = r#"<w:p><w:r><w:rPr><w:b/></w:rPr><w:t>Bold part</w:t></w:r><w:r><w:t xml:space="preserve"> followed by regular text.</w:t></w:r></w:p><w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r></w:p><w:p><w:r><w:t>Middle of a field.</w:t></w:r></w:p><w:p><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p><w:p><w:hyperlink r:id="rId1"><w:r><w:t>External link.</w:t></w:r></w:hyperlink></w:p><w:p><w:r><w:t>With a tab</w:t><w:tab/><w:t>after it.</w:t></w:r></w:p><w:p><w:r><w:t>Plain text after the field.</w:t></w:r></w:p>"#;
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("original.docx");
    let output = dir.path().join("edited.docx");
    fs::write(&source, fixture(body, false)).unwrap();
    let doc = DocxPackage::open_text(&source).unwrap();
    let paragraphs = doc.text_paragraphs().unwrap();
    assert_eq!(paragraphs.len(), 5);
    assert_eq!(paragraphs[0].text, "Bold part followed by regular text.");
    assert_eq!(paragraphs[1].text, "Middle of a field.");
    assert_eq!(paragraphs[3].text, "With a tab\tafter it.");
    for p in &paragraphs[1..4] {
        assert!(!p.editable, "{} must be locked", p.text);
        assert!(p.reason.is_some());
        assert!(doc
            .export_text(
                &output,
                &BTreeMap::from([(p.id.clone(), "Replacement".into())])
            )
            .is_err());
    }
    assert!(paragraphs[4].editable);
    assert!(!paragraphs[4].format_limited);
    assert!(!output.exists());

    let p = &paragraphs[0];
    assert!(p.editable && p.format_limited);
    for revision in [
        "Replace everything.",
        "Bold heading before the standard text.",
        "Bold part! followed by regular text.",
        "Bold parttt followed by regular text.",
    ] {
        let edits = BTreeMap::from([(p.id.clone(), revision.into())]);
        assert!(doc.filter_text_suggestions(&edits).unwrap().is_empty());
        assert!(doc.export_text(&output, &edits).is_err());
    }
    assert!(!output.exists());

    let revised = "Bold part followed by café & ordinary text.";
    let edits = BTreeMap::from([(p.id.clone(), revised.into())]);
    assert!(doc.filter_text_suggestions(&edits).unwrap().contains(&p.id));
    assert_eq!(doc.export_text(&output, &edits).unwrap().replacements, 1);
    let saved = entries(&fs::read(&output).unwrap());
    let before = entries(&fs::read(&source).unwrap());
    for (name, contents) in &before {
        if name != DOC {
            assert_eq!(saved[name], *contents);
        }
    }
    let expected = std::str::from_utf8(&before[DOC]).unwrap().replace(
        " followed by regular text.",
        " followed by café &amp; ordinary text.",
    );
    assert_eq!(saved[DOC], expected.as_bytes());
    let reopened = DocxPackage::open_text(&output)
        .unwrap()
        .text_paragraphs()
        .unwrap();
    assert_eq!(reopened[0].text, revised);
    assert!(reopened[0].format_limited);
}

#[test]
fn rejects_unauthorized_edits_and_saves_empty_edits_as_an_exact_copy() {
    let body = "<w:p><w:r><w:t>Plain text.</w:t></w:r></w:p>";
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("original.docx");
    let output = dir.path().join("edited.docx");
    let original = fixture(body, false);
    fs::write(&source, &original).unwrap();
    let doc = DocxPackage::open_text(&source).unwrap();
    let changed = BTreeMap::from([("paragraph-1".into(), "Edited.".into())]);
    assert!(doc.export_text(&source, &changed).is_err());
    let alias = dir.path().join("original-alias.docx");
    fs::hard_link(&source, &alias).unwrap();
    #[cfg(unix)]
    assert!(doc.export_text(&alias, &changed).is_err());
    for invalid in [
        ("paragraph-99", "A changed sentence."),
        ("paragraph-1", "Plain text."),
        ("paragraph-1", "A new\nline."),
        ("paragraph-1", "   "),
    ] {
        assert!(doc
            .export_text(
                &output,
                &BTreeMap::from([(invalid.0.into(), invalid.1.into())])
            )
            .is_err());
    }
    assert!(!output.exists());
    let copy = doc.export_text(&output, &BTreeMap::new()).unwrap();
    assert_eq!(copy.replacements, 0);
    assert_eq!(fs::read(&output).unwrap(), original);

    let protected = dir.path().join("protected.docx");
    fs::write(&protected, fixture(body, true)).unwrap();
    let doc = DocxPackage::open_text(&protected).unwrap();
    assert!(!doc.text_paragraphs().unwrap()[0].editable);
    assert!(doc.export_text(&output, &changed).is_err());
}
