import { expect, test, type Page } from '@playwright/test';
import JSZip from 'jszip';

const w = 'http://schemas.openxmlformats.org/wordprocessingml/2006/main';
const office = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships';
const relationships = 'http://schemas.openxmlformats.org/package/2006/relationships';
const markerPrefix = 'inkwellPreviewFixture_';
const mixedStart = 'During the course of testing, ';
const mixedEnd = 'the baseline stays fixed.';
const original = 'It is worth noting that the library closes at 6 p.m.';
const revised = 'The library closes at 6 p.m.';
const finding = {
  code: 'stock-framing',
  label: 'Stock introduction',
  message: 'Start with the main point.',
  excerpts: ['It is worth noting that'],
};
const paragraphs = [
  { id: 'paragraph-1', text: 'Library handbook', editable: true, findings: [], suggestionAvailable: false },
  { id: 'paragraph-2', text: original, editable: true, findings: [finding], suggestionAvailable: true },
  { id: 'paragraph-3', text: 'Evening hours', editable: true, findings: [], suggestionAvailable: false },
  { id: 'paragraph-4', text: original, editable: true, findings: [finding], suggestionAvailable: true },
];

async function markedDocx(mixed = false) {
  const zip = new JSZip();
  const p = (index: number, text: string, options: { heading?: boolean; newPage?: boolean; split?: boolean } = {}) => {
    const { heading, newPage, split } = options;
    const properties = heading || newPage
      ? `<w:pPr>${heading ? '<w:pStyle w:val="Heading1"/>' : ''}${newPage ? '<w:pageBreakBefore/>' : ''}</w:pPr>`
      : '';
    const runs = split
      ? ['It is worth ', text.slice('It is worth '.length)]
      : [text];
    return `<w:p>${properties}<w:bookmarkStart w:id="${index}" w:name="${markerPrefix}paragraph-${index}"/>${runs.map(run => `<w:r><w:t xml:space="preserve">${run}</w:t></w:r>`).join('')}<w:bookmarkEnd w:id="${index}"/></w:p>`;
  };
  zip.file('[Content_Types].xml', `<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/></Types>`);
  zip.file('_rels/.rels', `<Relationships xmlns="${relationships}"><Relationship Id="rIdDocument" Type="${office}/officeDocument" Target="word/document.xml"/></Relationships>`);
  zip.file('word/_rels/document.xml.rels', `<Relationships xmlns="${relationships}"><Relationship Id="rIdStyles" Type="${office}/styles" Target="styles.xml"/></Relationships>`);
  zip.file('word/styles.xml', `<w:styles xmlns:w="${w}"><w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="Heading 1"/><w:pPr><w:outlineLvl w:val="0"/></w:pPr><w:rPr><w:b/><w:sz w:val="34"/></w:rPr></w:style></w:styles>`);
  zip.file('word/document.xml', `<w:document xmlns:w="${w}"><w:body>
    ${p(1, paragraphs[0].text, { heading: true })}
    ${p(2, original, { split: true })}
    ${p(3, paragraphs[2].text, { heading: true, newPage: true })}
    <w:tbl><w:tblPr><w:tblW w:w="8000" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="8000"/></w:tblGrid><w:tr><w:tc>${mixed ? `<w:p><w:bookmarkStart w:id="4" w:name="${markerPrefix}paragraph-4"/><w:r><w:t xml:space="preserve">${mixedStart}</w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>${mixedEnd}</w:t></w:r><w:bookmarkEnd w:id="4"/></w:p>` : p(4, original, { split: true })}</w:tc></w:tr></w:tbl>
    <w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1200" w:right="1100" w:bottom="1200" w:left="1100"/></w:sectPr>
  </w:body></w:document>`);
  return { base64: await zip.generateAsync({ type: 'base64', compression: 'DEFLATE' }), markerPrefix };
}

async function openDocument(page: Page, broken = false, mixed = false) {
  const preview = await markedDocx(mixed);
  const review = mixed ? paragraphs.map(p => p.id === 'paragraph-4' ? { ...p, text: mixedStart + mixedEnd, formatLimited: true } : p) : paragraphs;
  await page.addInitScript(({ preview, paragraphs, broken, revised, mixedRevision }) => {
    const calls: { cmd: string; args: any }[] = [];
    Object.assign(window, { isTauri: true, __pageCalls: calls, __TAURI_INTERNALS__: {
      invoke: async (cmd: string, args: any = {}) => {
        calls.push({ cmd, args });
        if (cmd === 'studio_status') return { configured: false, model: 'unused', largeOutput: false };
        if (cmd === 'plugin:dialog|open') return '/tmp/handbook.docx';
        if (cmd === 'paraphrase_open') return { sessionId: 'handbook', name: 'handbook.docx', path: args.path, paragraphs };
        if (cmd === 'paraphrase_preview') {
          if (broken) throw new Error('Preview could not be prepared.');
          return preview;
        }
        if (cmd === 'paraphrase_suggest') return { text: args.paragraphId === 'paragraph-4' && mixedRevision ? mixedRevision : revised, similarity: { score: 79, protectedDetailsMatch: true, notes: [] } };
        if (cmd === 'plugin:dialog|save') return '/tmp/handbook-revised.docx';
        if (cmd === 'paraphrase_export') return { path: args.output, bytes: 1024, replacements: args.edits.length };
        throw new Error(`Unexpected request: ${cmd}`);
      },
    } });
  }, { preview, paragraphs: review, broken, revised, mixedRevision: mixed ? 'During testing, ' + mixedEnd : null });
  await page.goto('/');
  await page.getByRole('button', { name: 'Traditional Paraphraser', exact: true }).click();
  await page.getByRole('button', { name: 'Open Word document' }).click();
  await expect(page.getByRole('heading', { name: 'handbook.docx' })).toBeVisible();
}

test('reviews changes in place and keeps identical paragraphs separate', async ({ page }) => {
  await openDocument(page);
  const preview = page.locator('#pp-page-preview');
  await expect(preview).toBeVisible();
  const pages = preview.locator('section.docx');
  await expect(pages).toHaveCount(2);
  await expect(pages.first()).toContainText('Library handbook');
  await expect(pages.last()).toContainText('Evening hours');
  const first = pages.first().locator('p[data-pp-paragraph-id="paragraph-2"]');
  const second = pages.last().locator('table p[data-pp-paragraph-id="paragraph-4"]');
  await expect(first).toHaveClass(/pp-page-flagged/);
  await expect(second).toHaveClass(/pp-page-flagged/);

  await page.getByRole('button', { name: 'Next page', exact: true }).click();
  await expect(second).toBeInViewport();
  await second.click();
  await expect(second).toHaveClass(/pp-page-selected/);
  await expect(page.locator('#pp-inspector h2')).toContainText('Paragraph 4');
  await expect(page.locator('#pp-location')).toHaveText('Page 2 · Original text');
  await page.getByRole('button', { name: 'Suggest revision' }).click();
  await expect(page.getByRole('textbox', { name: 'Draft' })).toHaveValue(revised);
  await expect(second).toHaveText(original);
  await page.getByRole('button', { name: 'Accept edit' }).click();
  await expect(second).toHaveText(revised);
  await expect(second).toHaveClass(/pp-page-accepted/);
  await expect(page.locator('#pp-location')).toHaveText('Page 2 · Accepted edit');
  await expect(first).toHaveText(original);
  await expect(first).not.toHaveClass(/pp-page-accepted/);

  await page.getByRole('button', { name: 'Paragraph list', exact: true }).click();
  await expect(page.getByRole('button', { name: /^Paragraph 4,/ })).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByRole('textbox', { name: 'Draft' })).toHaveValue(revised);
  await page.getByRole('button', { name: 'Page view', exact: true }).click();
  await expect(second).toHaveText(revised);
  await page.getByRole('button', { name: 'Export DOCX' }).click();
  const exported = await page.evaluate(() => (window as any).__pageCalls.find((call: any) => call.cmd === 'paraphrase_export'));
  expect(exported.args.edits).toEqual([{ paragraphId: 'paragraph-4', text: revised }]);
  await page.getByRole('button', { name: 'Restore original' }).click();
  await expect(second).toHaveText(original);
  await expect(second).not.toHaveClass(/pp-page-accepted/);
  await expect(page.getByRole('button', { name: 'Export DOCX' })).toBeDisabled();
});

test('keeps the paragraph review available if the Word preview cannot open', async ({ page }) => {
  await openDocument(page, true);
  await expect(page.getByRole('button', { name: /^Paragraph 2,/ })).toBeVisible();
  await expect(page.locator('#pp-page-preview section.docx')).toHaveCount(0);
  await page.getByRole('button', { name: 'Suggest revision' }).click();
  await expect(page.getByRole('textbox', { name: 'Draft' })).toHaveValue(revised);
  await expect(page.getByRole('button', { name: 'Accept edit' })).toBeEnabled();
});

test('changes wording within one formatting span and keeps neighbouring bold text', async ({ page }) => {
  await openDocument(page, false, true);
  const paragraph = page.locator('#pp-page-preview p[data-pp-paragraph-id="paragraph-4"]');
  await paragraph.click();
  const bold = paragraph.locator('span').filter({hasText: mixedEnd}).last();
  await expect(bold).toHaveCSS('font-weight', '700');
  await page.getByRole('button', { name: 'Suggest revision' }).click();
  await expect(page.getByRole('textbox', { name: 'Draft' })).toHaveValue('During testing, ' + mixedEnd);
  await page.getByRole('button', { name: 'Accept edit' }).click();
  await expect(paragraph).toHaveText('During testing, ' + mixedEnd);
  await expect(bold).toHaveCSS('font-weight', '700');
  await expect(bold).toHaveText(mixedEnd);
  await page.getByRole('button', {name:'Restore original'}).click();
  await expect(paragraph).toHaveText(mixedStart + mixedEnd);
});
