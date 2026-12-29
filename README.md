# Inkwell

A Windows and Linux document workspace built with Rust, Tauri 2 and TypeScript. **Traditional Paraphraser** reviews Word text offline, **Image studio** reimagines selected images using OpenAI, and **PDF optimizer** creates CMYK PDFs with adjustable ink density.

## Windows download and updates

Get the setup executable from the [latest public release](https://github.com/codewithgabriel/CYMK-PDF-Converter/releases/latest). Close Inkwell and run the new installer to update the existing installation. New users can run the same installer. Updates are installed manually; there is no in-app auto-updater. Image generation requires the user's OpenAI API key in **AI settings**; the developer's `.env` is never distributed.

## Traditional Paraphraser

In the desktop app, choose **Traditional Paraphraser** and open a `.docx`. **Page view** shows the Word document with headings, images, and tables in context. Click a paragraph to review it in the side panel, or use **Find** and the arrows to jump between flagged paragraphs, available suggestions, and accepted edits. Red highlights indicate style findings and green marks show accepted wording. **Paragraph list** is also available for scanning text or when the page preview cannot render a document. Style findings do not establish authorship or predict a detector result.

Select a paragraph and click **Suggest revision** to put proposed wording in the draft box. The result appears beside the draft, including when the rules find no safe edit. You can also type your own draft. The score compares wording with the original, and detail checks can flag changes to things like numbers and negation. Compare both texts before accepting; the page keeps the original wording until you accept the edit. The built-in rules run offline without a model or an API key.

Use **Find → All paragraphs** to review without filtering by style findings. **Sentence review** appears after **Suggest revision** and shows which sentences received a structural rewrite, which received a copyedit, and which you can revise by hand. When several structural rules apply, Inkwell favors varied openings and sentence lengths while preserving the protected details. **Find → Structural rewrites** jumps to paragraphs with those drafts. **See wording changes** compares the draft with the original.

Some structural rules put a result, cause, or research gap first and rebuild the rest of the sentence around it. These rules keep the original claim, figures, qualifiers, and citations. Review the wording to make sure it still expresses your intended point.

The review flags technical terms and abbreviations. Suggestions can add a plain-language explanation while keeping the technical term, and spell out the first use of a known abbreviation in each paragraph. Inkwell looks for definitions in the document and uses a built-in glossary. When a meaning is uncertain, the review leaves it for you to confirm.

Use **Revise all paragraphs** to apply the available offline suggestions across the open document in one pass. The app preserves your existing drafts and accepted edits, reports the paragraphs it skipped, and previews the revisions before you save a new copy with **Export DOCX**.

**Use spaCy offline** is an optional English mode. spaCy checks the original sentences for clause boundaries. If a complex sentence joins two complete statements, Inkwell can give each statement its own sentence and keep the connector that links them. The built-in wording rules then refine that draft. Inkwell checks protected details and Word formatting before showing the result. After setup, both **Suggest revision** and **Revise all paragraphs** work with spaCy entirely on your computer. Inkwell uses its regular rules when spaCy finds no suitable edit, is unavailable, or its draft fails validation.

Install spaCy 3.8 and the English 3.8.0 model in a Python environment, then launch Inkwell with that environment active. A one-time installation needs internet access.

```sh
python -m pip install "spacy>=3.8,<3.9" "https://github.com/explosion/spacy-models/releases/download/en_core_web_sm-3.8.0/en_core_web_sm-3.8.0-py3-none-any.whl"
```

If Inkwell starts from a launcher outside that environment, set `INKWELL_SPACY_PYTHON` to the full path of its Python executable and restart Inkwell. On Linux the default executable is `python3`, and on Windows it is `python`.

Export creates a new Word document with only your accepted paragraphs changed. It retains the original styles, font settings, paragraph properties, margins, alignment, images, and package contents. In a mixed-format paragraph, a revision must stay within one consistently formatted span; this keeps neighbouring bold, italic, and other styling on the original text. Word fields, links, and other complex content can still be read-only. Page view approximates Word's pagination, and text changes can affect wrapping. Headers and footnotes stay unchanged, and review highlights never become part of the exported file.

## Word image studio

Open a `.docx` file in **Image studio**. The document appears in a page preview, with a comment button beside each supported embedded image and a navigable image list. Click an image to open its inspector.

1. Choose **Realistic**, **Refine**, or **Illustrate**. Add instructions if you want; leaving them empty uses the reference image and optional nearby text.
2. Review the **Use document context** toggle and the nearby text before sending a request. Choose image quality and resolution, then click **Generate image**.
3. Compare the generated draft with the original using the comparison slider. Generate more drafts if needed. **Use this image** applies only that occurrence to the preview; other placements of the same source remain unchanged.
4. **Export DOCX** saves a new file containing only accepted replacements. **Restore original** reverses an accepted replacement. Drafts are held in memory for the current document session; export before closing.

Opening a document never generates images automatically. Generation uses the OpenAI Images Edits API from the **Rust backend**, defaults to `gpt-image-2.5-sunburst`, and returns PNG images. Standard resolution uses a 1536-pixel long edge; larger output uses 2560 pixels, subject to the model's supported aspect ratio and size limits. The larger setting is experimental. `high` and `medium` quality are selectable. There are no automatic retries of billable image requests.

### API key setup

For local development, add a key to the project-root `.env`:

```dotenv
OPENAI_API_KEY=your_api_key
OPENAI_IMAGE_MODEL=gpt-image-2.5-sunburst
```

The existing `OPENAI_KEY` name is also supported. `.env` is ignored by Git and is read at runtime by debug Rust builds only. The file is never bundled into the frontend or installer. Public builds contain no developer key. Restart the desktop process after editing it.

Public-build users can enter their own key through **AI settings**; it remains in native memory for that app session. Runtime `OPENAI_API_KEY` / `OPENAI_KEY` environment variables also work. API charges go to the connected OpenAI project. For broad distribution with a shared company account, use an authenticated hosted service.

The explicitly requested two-person private edition enables the opt-in Cargo feature `private-key` and receives `INKWELL_PRIVATE_API_KEY` from a GitHub Actions repository secret at compile time. It starts with AI configured and does not ask users for a key. This key can be extracted from the executable: distribute that installer only to its intended recipients. The **Private Windows installer** workflow refuses to run or publish in a public repository. The public workflow does not enable this feature. `.env` and keys are never committed; the build checks inclusion without logging the key. Private releases require repository access and use HTTPS for downloads.

Only the selected embedded image, the user's instructions, and optional nearby text/alternative text are sent to OpenAI, and only on Generate. The complete document is not uploaded. Local opening, preview, export, and PDF optimization do not call OpenAI.

### Document fidelity and limits

Export retains the original DOCX package and raw-copies unchanged ZIP members. It adds a PNG and a new image relationship for each accepted occurrence while retaining existing text, tables, styles, drawing geometry, page settings, headers, footers and original media. It saves atomically to a new filename. External relationships are disabled only in the preview and preserved in exports.

The preview uses `docx-preview` in an isolated shadow root. Documents without explicit page breaks are paginated locally by measuring text blocks and table rows; this is an approximation of Word layout, not a full Word editor. Complex columns, large merged rows, shapes, charts, tracked changes, fields and unusual fonts may render differently. Existing layout XML is not repaginated on export. Source pictures must be embedded PNG, JPEG or WebP for AI editing; other media are preserved with an explanatory message. Some Word vector pictures provide a raster fallback, which can be edited.

Limits: 80 MB input archive, 256 MB expanded archive, 250 detected image placements, 20 MB per editable image, 60 megapixels per source image. Signed, password-protected, macro-bearing and unsupported strict-XML files are rejected with instructions to save a suitable copy. AI can reinterpret details or text, so inspect generated drafts before accepting them; there is no guarantee of exact reconstruction or factual correctness.

### Verify the studio

```sh
npm run build
cargo test --manifest-path src-tauri/Cargo.toml --no-default-features
# Install the isolated test browser once:
npx playwright install chromium
# Generates a synthetic fixture and runs UI tests with mocked API calls:
npm run test:ui
```

Optional local-only validation against a real document (no OpenAI request):

```sh
cargo run --manifest-path src-tauri/Cargo.toml --no-default-features --example inspect_docx -- /path/to/sample.docx output/sample-qa
```

One explicitly billable integration check, using a synthetic mockup, an empty prompt, and its surrounding synthetic text:

```sh
cargo run --manifest-path src-tauri/Cargo.toml --no-default-features --example studio_check -- output/studio-qa --live
```

Reference: [OpenAI image generation guide](https://developers.openai.com/api/docs/guides/image-generation).

## Color and quality

Ghostscript's `pdfwrite` device preserves text and vector drawing commands while converting colors to CMYK. A first pass removes input transfer functions and normalizes colors; a second applies the selected density directly to PDF colors and embedded images. Transfer adjustments are baked into the output, so the printer does not need to interpret PDF transfer functions. Full pages are **not** rasterized.

100% retains converted ink levels; 0% produces white printed pages. Density scales CMYK ink coverage; it is **not a measured percentage of physical printer ink saved**. Color conversion can change out-of-gamut colors. Test a page with your actual printer and paper before a large print run.

Text stays selectable and vectors stay sharp. Embedded images retain their pixel dimensions (no downsampling); converted color/gray images use high-quality JPEG at quality 95 to avoid expanding existing compressed images into huge lossless CMYK data. JPEG recompression introduces a small amount of loss and output size depends on the document. The old 300/600 DPI argument remains accepted for client compatibility but does not rasterize or resize pages; the desktop interface now always preserves original resolution.

Keep the original: this creates a print copy. Forms, links, accessibility tags, layers and metadata may change during PDF rewriting; digital signatures will not remain valid. Malformed or password-protected documents may be rejected. Live cancellation and preview are not yet implemented.

## Development

Install Node.js 22+, Rust stable, and Ghostscript 10+. Tauri desktop development also requires platform prerequisites (Windows MSVC Build Tools / WebView2; Linux WebKitGTK 4.1).

```sh
npm ci
npm run tauri dev
```

In development, Ghostscript is found on PATH (`gs` on Linux, `gswin64c` on Windows) or via `INKWELL_GS`. Windows production builds require the bundled runtime and never depend on a separate Ghostscript installation. Linux builds use system Ghostscript (`gs`); the Debian package declares it as a dependency. `npm run dev` previews the interface in a browser; file conversion requires the desktop app.

```sh
cargo test --manifest-path src-tauri/Cargo.toml --no-default-features
cargo test --manifest-path src-tauri/Cargo.toml --no-default-features --test conversion -- --ignored
cargo run --manifest-path src-tauri/Cargo.toml --no-default-features --bin inkwell-convert -- input.pdf output.pdf 80 300
```

## Run on Ubuntu / Debian Linux

The application source is in `/home/gabriel/Documents/CYMK-PDF-Converter`. The browser at localhost:5173 is a UI preview, not the desktop application.

Install native development prerequisites once in your own terminal (sudo may prompt for your Linux password):

```sh
sudo apt update
sudo apt install -y build-essential curl wget file libssl-dev libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev patchelf ghostscript pkg-config
```

Rust and Node.js are already installed on the current machine. From the project folder, launch the actual app:

```sh
cd /home/gabriel/Documents/CYMK-PDF-Converter
npm ci
npm run tauri dev
```

The first launch downloads and compiles Rust dependencies; it requires internet access and may take several minutes. A separate native Inkwell window opens when compilation finishes. Stop an existing `npm run dev` preview with Ctrl+C before launching so port 5173 is available.

In the native window, choose a PDF, select 80% density, then click Save optimized PDF and choose a new destination. Open the saved file in your normal PDF viewer. Compare a colored or illustrated page with the original. At 100%, colors remain at converted strength; at 0%, output is intentionally white.

To build a Linux application and `.deb` installer:

```sh
npm run tauri build
```

Application binary: `src-tauri/target/release/inkwell`. Debian installer: `src-tauri/target/release/bundle/deb/*.deb`. Install the `.deb` using `sudo apt install ./path-to-the-generated-file.deb` so apt also resolves runtime dependencies, then launch Inkwell from the applications menu. No Windows runtime bundle is needed for Linux builds.

For a quick engine-only test without the desktop GUI:

```sh
cargo run --release --manifest-path src-tauri/Cargo.toml --no-default-features --bin inkwell-convert -- tests/Further_Mathematics_SSSC_2.pdf output/linux-test.pdf 80 300
```

The output directory must exist. Development builds omit large debug symbols to reduce disk usage.

## Build a Windows installer

On Windows x64, with 7-Zip on PATH:

```powershell
npm ci
./scripts/bundle-ghostscript.ps1
npm run tauri build
```

Installer: `src-tauri/target/release/bundle/nsis/*-setup.exe`. The installer bundles Ghostscript and the offline WebView2 installer. End users do not need Rust, Node or Ghostscript. The GitHub Actions **Windows installer** workflow runs Rust, PDF engine and interface tests, builds the installer, and checks installation and desktop startup on Windows before uploading the setup executable. A manual run produces an Actions artifact. Pushing a version tag also publishes a public GitHub release, installer checksums and the bundled runtime manifest after these checks pass. This replaces the older workflow tied to the 0.1.0 artifact. Builds are unsigned until you configure a code-signing certificate, so Windows may display a publisher warning. The automated startup check does not replace hands-on verification on a client's Windows PC.

Before tagging a release, update the version in `package.json`, both lockfiles, `src-tauri/Cargo.toml`, and `src-tauri/tauri.conf.json`; add `release-notes/v<version>.md`. `node scripts/check-version.mjs` checks that the versions agree. Keep the application identifier and NSIS install mode unchanged so the new installer updates the existing app.

The bundle script resolves the latest official Artifex x64 release and checks its published SHA-256 digest before extraction. It records the exact release in UPSTREAM.json. Archive this manifest with releases; for reproducible release builds, pin the approved upstream release and digest instead of resolving latest.

## Distribution license

Project license: **AGPL-3.0-or-later**. Ghostscript is AGPL/commercial dual licensed. Distribute applicable license notices and corresponding source for the exact bundled Ghostscript version and this app in accordance with AGPL, or obtain appropriate commercial licensing before a proprietary release. Keep the runtime resource directories and notices intact. See https://www.ghostscript.com/licensing/ and https://www.gnu.org/licenses/agpl-3.0.html.
