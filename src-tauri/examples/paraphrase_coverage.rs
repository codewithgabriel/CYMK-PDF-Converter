//! Local QA: how many sentences of a document does the rewriter restructure?
//! Usage: paraphrase_coverage SOURCE.docx [--show unchanged|copyedit|structural]
use inkwell::{docx::DocxPackage, paraphrase};
use std::path::PathBuf;

fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args().collect();
    let source = PathBuf::from(args.get(1).ok_or("Usage: paraphrase_coverage SOURCE.docx")?);
    let show = args
        .iter()
        .position(|arg| arg == "--show")
        .and_then(|i| args.get(i + 1))
        .cloned();
    let package = DocxPackage::open_text(&source)?;
    let (mut structural, mut copyedit, mut unchanged) = (0, 0, 0);
    for paragraph in package.text_paragraphs()? {
        if !paragraph.editable {
            continue;
        }
        let (_, _, review) = paraphrase::review_sentences(&paragraph.text, true);
        for row in review {
            // Headings, captions and labels are not prose sentences.
            if row.original.split_whitespace().count() < 6 || !row.original.trim_end().ends_with('.') {
                continue;
            }
            match row.kind {
                "structural" => structural += 1,
                "copyedit" => copyedit += 1,
                _ => unchanged += 1,
            }
            if show.as_deref() == Some(row.kind) {
                println!("- {}", row.original.trim());
                if row.kind != "unchanged" {
                    println!("  => {}", row.revised.trim());
                }
            }
        }
    }
    let total = structural + copyedit + unchanged;
    println!("sentences {total}: structural {structural}, copyedit {copyedit}, unchanged {unchanged}");
    Ok(())
}
