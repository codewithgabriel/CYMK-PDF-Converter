import { test, expect, type Page } from '@playwright/test';

const original = 'It is worth noting that the library closes at 6 p.m.';
const suggested = 'The library closes at 6 p.m.';
const finding = {
  code: 'wordy-opener', label: 'Wordy opener',
  message: 'Consider dropping this lead-in and starting with the main point.',
  excerpts: ['It is worth noting that'],
};
type FixtureParagraph = {
  id: string;
  text: string;
  editable: boolean;
  reason?: string;
  findings: typeof finding[];
  suggestionAvailable?: boolean;
  suggestionKind?: 'copyedit' | 'structural';
  fixtureSuggestion?: string;
  fixtureSentenceReview?: {
    original: string;
    revised: string;
    kind: 'copyedit' | 'structural' | 'unchanged';
    reason?: 'rule' | 'format';
  }[];
};
const paragraphs: FixtureParagraph[] = [
  { id: 'p1', text: original, editable: true, findings: [finding] },
  { id: 'p2', text: 'A literal <em>example</em> in a paragraph.', editable: true, findings: [] },
  { id: 'p3', text: 'Reference field.', editable: false, reason: 'Contains a Word field.', findings: [] },
];

async function desk(page: Page, rows = paragraphs, mode: 'rewrite' | 'unchanged' | 'error' = 'rewrite', spaCy: 'used' | 'unavailable' = 'used') {
  await page.addInitScript(({ rows, suggested, mode, spaCy }) => {
    const calls: { cmd: string; args: any }[] = [];
    Object.assign(window, {
      isTauri: true, __ppCalls: calls, __TAURI_INTERNALS__: {
        invoke: async (cmd: string, args: any = {}) => {
          calls.push({ cmd, args });
          if (cmd === 'studio_status') return { configured: false, model: 'unused', largeOutput: false };
          if (cmd === 'plugin:dialog|open') return '/tmp/schedule.docx';
          if (cmd === 'paraphrase_open') return { name: 'schedule.docx', path: args.path, sessionId: 'doc-1', paragraphs: rows };
          if (cmd === 'paraphrase_suggest_all') {
            const suggestions = rows.filter(row => row.editable && row.fixtureSuggestion && !args.excludeParagraphIds.includes(row.id))
              .map(row => ({ paragraphId: row.id, text: row.fixtureSuggestion, suggestionKind: row.suggestionKind ?? 'copyedit' }));
            return args.parserAssisted ? { suggestions, parserStatus: spaCy } : suggestions;
          }
          if (cmd === 'paraphrase_suggest') {
            if (mode === 'error') throw new Error('The document is unavailable.');
            const paragraph = rows.find(row => row.id === args.paragraphId)!;
            if (mode === 'unchanged') return {
              text: paragraph.text,
              sentenceReview: paragraph.fixtureSentenceReview,
              similarity: { score: 100, protectedDetailsMatch: true, notes: [] },
              parserStatus: args.parserAssisted ? spaCy : undefined,
            };
            return { text: paragraph.fixtureSuggestion ?? suggested, suggestionKind: paragraph.suggestionKind, sentenceReview: paragraph.fixtureSentenceReview, similarity: { score: 78, protectedDetailsMatch: true, notes: [] }, parserStatus: args.parserAssisted ? spaCy : undefined };
          }
          if (cmd === 'paraphrase_compare') return args.text.includes('7 p.m.') ?
            { score: 66, protectedDetailsMatch: false, notes: ['The original time may have changed.'] } :
            { score: 83, protectedDetailsMatch: true, notes: [] };
          if (cmd === 'plugin:dialog|save') return '/tmp/schedule-revised.docx';
          if (cmd === 'paraphrase_export') return { path: args.output, bytes: 5361, replacements: args.edits.length };
          throw new Error(`Unexpected request: ${cmd}`);
        },
      },
    });
  }, { rows, suggested, mode, spaCy });
  await page.goto('/');
  await page.getByRole('button', { name: 'Traditional Paraphraser', exact: true }).click();
  await page.getByRole('button', { name: 'Open Word document' }).click();
  await expect(page.getByRole('heading', { name: 'schedule.docx' })).toBeVisible();
}

test('marks style on open, reviews similarity, and exports only accepted edits', async ({ page }) => {
  await desk(page);
  await expect(page.locator('.pp-paragraph mark')).toHaveText('It is worth noting that');
  await expect(page.locator('.pp-findings')).toContainText('Wordy opener');
  await expect(page.getByRole('button', { name: 'Export DOCX' })).toBeDisabled();
  let commands = await page.evaluate(() => (window as any).__ppCalls.map((c: any) => c.cmd));
  expect(commands).not.toContain('paraphrase_suggest');
  await page.getByRole('button', { name: 'Suggest revision' }).click();
  const draft = page.getByRole('textbox', { name: 'Draft' });
  await expect(draft).toHaveValue(suggested);
  await expect(draft).toBeFocused();
  await expect(page.locator('#pp-suggestion-notice')).toContainText('Suggestion added below.');
  await page.getByText('See wording changes', { exact: true }).click();
  await expect(page.locator('#pp-wording-changes del').first()).toContainText('worth noting');
  await expect(page.locator('#pp-score')).toHaveText('78%');
  await page.getByRole('button', { name: 'Accept edit' }).click();
  await expect(page.locator('#pp-file-state')).toContainText('1 accepted edit');
  await draft.fill('The library closes at 7 p.m.');
  await expect(page.locator('#pp-score')).toHaveText('66%');
  await expect(page.locator('#pp-comparison-notes')).toContainText('The original time may have changed.');
  await page.getByRole('button', { name: 'Export DOCX' }).click();
  await expect(page.locator('#pp-status')).toContainText('Saved 1 accepted edit');
  const requests = await page.evaluate(() => (window as any).__ppCalls.filter((c: any) => c.cmd === 'paraphrase_export'));
  expect(requests[0].args).toEqual({
    sessionId: 'doc-1', output: '/tmp/schedule-revised.docx', edits: [{ paragraphId: 'p1', text: suggested }],
  });
  await page.getByRole('button', { name: 'Restore original' }).click();
  await expect(draft).toHaveValue(original);
  await expect(page.getByRole('button', { name: 'Export DOCX' })).toBeDisabled();
  commands = await page.evaluate(() => (window as any).__ppCalls.map((c: any) => c.cmd));
  expect(commands).not.toContain('studio_generate');
});

test('shows what a technical term means next to the proposed abbreviation expansion', async ({ page }) => {
  const source = 'The IDS monitors for concept drift.';
  const revision = 'The intrusion detection system (IDS) monitors for concept drift, a change over time in how inputs relate to the outcome.';
  await desk(page, [{
    id: 'p1', text: source, editable: true, suggestionAvailable: true, fixtureSuggestion: revision,
    findings: [
      { code: 'technical-term', label: 'Technical term', message: 'a change over time in how inputs relate to the outcome', excerpts: ['concept drift'] },
      { code: 'abbreviation', label: 'Abbreviation to expand', message: 'Spell out the first use in this paragraph.', excerpts: ['IDS'] },
    ],
  }]);
  const findings = page.getByRole('list', { name: 'Style findings' });
  await expect(findings.getByText('concept drift', { exact: true })).toBeVisible();
  await expect(findings).toContainText('a change over time in how inputs relate to the outcome');
  await expect(findings).toContainText('Abbreviation to expand');
  await page.getByRole('button', { name: 'Suggest revision' }).click();
  await expect(page.getByRole('textbox', { name: 'Draft' })).toHaveValue(revision);
});

test('revises all eligible paragraphs in one pass and preserves existing edits and drafts', async ({ page }) => {
  const rows: FixtureParagraph[] = [
    { ...paragraphs[0], fixtureSuggestion: suggested },
    { ...paragraphs[1], fixtureSuggestion: 'Here is a literal example.' },
    paragraphs[2],
    { id: 'p4', text: 'The crew finished the work in January.', editable: true, findings: [], fixtureSuggestion: 'In January, the crew finished the work.' },
    { id: 'p5', text: 'The north gate is green.', editable: true, findings: [] },
  ];
  await desk(page, rows);
  await page.getByRole('button', { name: 'Suggest revision' }).click();
  await page.getByRole('button', { name: 'Accept edit' }).click();
  await page.getByRole('button', { name: /^Paragraph 2\b/ }).click();
  const draft = page.getByRole('textbox', { name: 'Draft' });
  await draft.fill('An example of my own.');

  await page.getByRole('button', { name: 'Revise all paragraphs' }).click();
  await expect(page.locator('#pp-status')).toContainText('Applied 1 offline revision. Skipped 4 paragraphs.');
  await expect(page.locator('#pp-status')).toContainText('Preserved 2 paragraphs with existing edits or drafts.');
  await expect(page.locator('#pp-file-state')).toContainText('2 accepted edits');
  await expect(draft).toHaveValue('An example of my own.');
  await expect(page.getByRole('button', { name: /^Paragraph 4\b/ })).toContainText('Accepted');
  await page.getByRole('button', { name: 'Export DOCX' }).click();
  await expect(page.locator('#pp-status')).toContainText('Saved 2 accepted edits');

  const commands = await page.evaluate(() => (window as any).__ppCalls);
  expect(commands.filter((call: any) => call.cmd === 'paraphrase_suggest_all').map((call: any) => call.args)).toEqual([
    { sessionId: 'doc-1', excludeParagraphIds: ['p1', 'p2'] },
  ]);
  expect(commands.find((call: any) => call.cmd === 'paraphrase_export').args.edits).toEqual([
    { paragraphId: 'p1', text: suggested },
    { paragraphId: 'p4', text: rows[3].fixtureSuggestion },
  ]);
});

test('uses spaCy only when selected and carries the option into a bulk revision', async ({ page }) => {
  const rows = [{ ...paragraphs[0], fixtureSuggestion: suggested }, ...paragraphs.slice(1)];
  await desk(page, rows);
  const toggle = page.getByRole('checkbox', { name: 'Use spaCy offline' });
  await expect(toggle).not.toBeChecked();
  await page.getByRole('button', { name: 'Suggest revision' }).click();
  expect(await page.evaluate(() => (window as any).__ppCalls.find((c: any) => c.cmd === 'paraphrase_suggest').args))
    .toEqual({ sessionId: 'doc-1', paragraphId: 'p1' });
  await page.getByRole('button', { name: 'Discard draft' }).click();
  await toggle.check();
  await page.getByRole('button', { name: 'Suggest revision' }).click();
  await expect(page.locator('#pp-suggestion-notice')).toContainText('Local spaCy checked sentence structure.');
  await page.getByRole('button', { name: 'Discard draft' }).click();
  await page.getByRole('button', { name: 'Revise all paragraphs' }).click();
  await expect(page.locator('#pp-status')).toContainText('Applied 1 offline revision.');
  await expect(page.locator('#pp-status')).toContainText('Local spaCy checked sentence structure.');
  expect(await page.evaluate(() => (window as any).__ppCalls.filter((c: any) => c.cmd === 'paraphrase_suggest' || c.cmd === 'paraphrase_suggest_all').slice(1)))
    .toEqual([
      { cmd: 'paraphrase_suggest', args: { sessionId: 'doc-1', paragraphId: 'p1', parserAssisted: true } },
      { cmd: 'paraphrase_suggest_all', args: { sessionId: 'doc-1', excludeParagraphIds: [], parserAssisted: true } },
    ]);
});

test('shows the built-in revision when opted-in spaCy is unavailable', async ({ page }) => {
  await desk(page, paragraphs, 'rewrite', 'unavailable');
  await page.getByRole('checkbox', { name: 'Use spaCy offline' }).check();
  await page.getByRole('button', { name: 'Suggest revision' }).click();
  await expect(page.getByRole('textbox', { name: 'Draft' })).toHaveValue(suggested);
  await expect(page.locator('#pp-suggestion-notice')).toContainText('Local spaCy is unavailable. Inkwell used the built-in rules.');
  await expect(page.getByRole('button', { name: 'Accept edit' })).toBeEnabled();
});

test('explains when the local rules have no safe revision and keeps the current draft', async ({ page }) => {
  await desk(page, paragraphs, 'unchanged');
  const draft = page.getByRole('textbox', { name: 'Draft' });
  const notice = page.locator('#pp-suggestion-notice');
  await page.getByRole('button', { name: 'Suggest revision' }).click();
  await expect(notice).toBeVisible();
  await expect(notice).toContainText('No revision suggested.');
  await expect(draft).toHaveValue(original);
  await expect(page.getByRole('button', { name: 'Accept edit' })).toBeDisabled();

  const manual = 'The library closes every evening at 6 p.m.';
  await draft.fill(manual);
  await expect(notice).toBeEmpty();
  await page.getByRole('button', { name: 'Replace with suggestion' }).click();
  await expect(notice).toContainText('Your draft is unchanged');
  await expect(draft).toHaveValue(manual);
  await expect(page.getByRole('button', { name: 'Accept edit' })).toBeEnabled();
});

test('keeps rule errors next to the draft and lets the user try again', async ({ page }) => {
  await desk(page, paragraphs, 'error');
  const draft = page.getByRole('textbox', { name: 'Draft' });
  const button = page.getByRole('button', { name: 'Suggest revision' });
  await button.click();
  await expect(page.locator('#pp-suggestion-notice')).toContainText('The document is unavailable.');
  await expect(draft).toHaveValue(original);
  await expect(button).toBeEnabled();
});

test('checks every sentence of an unflagged paragraph and surfaces unchanged sentences', async ({ page }) => {
  const unchanged = 'The new fittings are blue.';
  const mixedStyle = 'The pipes were tested by the engineer.';
  const rows: FixtureParagraph[] = [
    paragraphs[0],
    { ...paragraphs[1], text: `The valves were replaced by the crew. ${unchanged} ${mixedStyle}`,
      fixtureSuggestion: `The crew replaced the valves. ${unchanged} ${mixedStyle}`,
      fixtureSentenceReview: [
        { original: 'The valves were replaced by the crew.', revised: 'The crew replaced the valves.', kind: 'structural' },
        { original: unchanged, revised: unchanged, kind: 'unchanged', reason: 'rule' },
        { original: mixedStyle, revised: mixedStyle, kind: 'unchanged', reason: 'format' },
      ],
    },
  ];
  await desk(page, rows);
  await page.getByRole('combobox', { name: 'Find paragraphs' }).selectOption('all');
  await page.getByRole('button', { name: 'Next review paragraph' }).click();
  await expect(page.getByRole('heading', { name: 'Paragraph 2', exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Suggest revision' }).click();
  const review = page.locator('#pp-sentence-review');
  await expect(review).toContainText('3 sentences checked');
  await expect(review.locator('li')).toHaveCount(3);
  await expect(review.locator('li').first()).toContainText('Structural rewrite');
  await expect(review.locator('li').nth(1)).toContainText(unchanged);
  await expect(review.locator('li').nth(1)).toContainText('The local rules found no safe revision.');
  await expect(review.locator('li').last()).toContainText(mixedStyle);
  await expect(review.locator('li').last()).toContainText('Unchanged');
  await expect(review.locator('li').last()).toContainText('The revision crossed Word formatting boundaries.');
  const draft = page.getByRole('textbox', { name: 'Draft' });
  await review.getByRole('button', { name: 'Edit draft' }).click();
  await expect(draft).toBeFocused();
  await draft.fill('Blue fittings replaced the old valves.');
  await expect(review).toContainText('These are the results of the last pass.');
});

test('shows the sentence review when no automatic revision is safe', async ({ page }) => {
  await desk(page, [{ ...paragraphs[0], fixtureSentenceReview: [{ original, revised: original, kind: 'unchanged' }] }], 'unchanged');
  await page.getByRole('button', { name: 'Suggest revision' }).click();
  await expect(page.locator('#pp-sentence-review')).toContainText('1 sentence checked');
  await expect(page.locator('#pp-sentence-review')).toContainText('1 unchanged');
  await expect(page.getByRole('button', { name: 'Accept edit' })).toBeDisabled();
});

test('opens a paragraph that has a revision and filters to those with revisions available', async ({ page }) => {
  const rows = [
    { ...paragraphs[0], suggestionAvailable: false },
    { ...paragraphs[1], suggestionAvailable: true },
    { ...paragraphs[2], suggestionAvailable: false },
  ];
  await desk(page, rows);
  const selected = page.getByRole('button', { name: /Paragraph 2, suggestion available/ });
  await expect(selected).toHaveAttribute('aria-pressed', 'true');
  await page.getByRole('button', { name: 'Suggestions 1' }).click();
  await expect(page.locator('.pp-paragraph')).toHaveCount(1);
  await expect(selected).toBeVisible();
});

test('prioritizes structural rewrites and distinguishes them from copyedits', async ({ page }) => {
  const structural = 'The crew replaced the valves.';
  const rows: FixtureParagraph[] = [
    { ...paragraphs[0], suggestionAvailable: true, suggestionKind: 'copyedit' },
    { ...paragraphs[1], text: 'The valves were replaced by the crew.', suggestionKind: 'structural', fixtureSuggestion: structural },
    paragraphs[2],
  ];
  await desk(page, rows);
  const scope = page.getByRole('combobox', { name: 'Find paragraphs' });
  await expect(scope).toHaveValue('structural');
  await expect(page.getByRole('heading', { name: 'Paragraph 2', exact: true })).toBeVisible();
  await expect(page.locator('.pp-suggestion-type')).toContainText('Structural rewrite');
  await expect(page.getByRole('button', { name: 'Next review paragraph' })).toBeDisabled();
  await scope.selectOption('suggestions');
  await page.getByRole('button', { name: 'Next review paragraph' }).click();
  await expect(page.getByRole('heading', { name: 'Paragraph 1', exact: true })).toBeVisible();
  await expect(page.locator('.pp-suggestion-type')).toContainText('Copyedit');
  await page.getByRole('button', { name: 'Suggest revision' }).click();
  await expect(page.locator('#pp-suggestion-notice')).toContainText('Copyedit added below.');
  await page.getByRole('button', { name: 'Structural rewrites 1', exact: true }).click();
  await expect(page.locator('.pp-paragraph')).toHaveCount(1);
  await expect(page.locator('.pp-paragraph')).toHaveAccessibleName('Paragraph 2, structural rewrite');
  await page.getByRole('button', { name: 'Suggest revision' }).click();
  await expect(page.locator('#pp-suggestion-notice')).toContainText('Structural rewrite added below.');
  await expect(page.getByRole('textbox', { name: 'Draft' })).toHaveValue(structural);
});

test('filters style findings across pages and protects complex paragraphs', async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 700 });
  const extra = Array.from({ length: 38 }, (_, n) => ({ id: `extra-${n}`, text: 'More document text.', editable: true, findings: [] }));
  const rows = [...paragraphs, ...extra, { id: 'tail', text: original, editable: true, findings: [finding] }];
  await desk(page, rows);
  await expect(page.locator('.pp-paragraph')).toHaveCount(40);
  await page.getByRole('button', { name: 'Flagged 2' }).click();
  await expect(page.locator('.pp-paragraph')).toHaveCount(2);
  await expect(page.getByRole('button', { name: /^Paragraph 42,/ })).toBeVisible();
  await page.getByRole('button', { name: 'All', exact: true }).click();
  await page.getByRole('button', { name: /^Paragraph 3,/ }).click();
  await expect(page.getByRole('region', { name: 'Paragraph review' })).toContainText('Contains a Word field.');
  await expect(page.getByRole('textbox', { name: 'Draft' })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Paragraph 2', exact: true })).toContainText('A literal <em>example</em>');
  expect(await page.locator('.pp-paragraphs em').count()).toBe(0);
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
  await page.getByRole('button', { name: 'Next paragraphs' }).click();
  await expect(page.locator('.pp-paragraph')).toHaveCount(2);
});

test('keeps manual drafts when switching paragraphs and guards against discarding them', async ({ page }) => {
  await desk(page);
  const draft = page.getByRole('textbox', { name: 'Draft' });
  await draft.fill('The library closes every day at 6 p.m.');
  await expect(page.getByRole('button', { name: 'Replace with suggestion' })).toBeVisible();
  await page.getByRole('button', { name: 'Paragraph 2', exact: true }).click();
  await page.getByRole('button', { name: /^Paragraph 1,/ }).click();
  await expect(draft).toHaveValue('The library closes every day at 6 p.m.');
  await page.getByRole('button', { name: 'Open another' }).click();
  await expect(page.getByRole('dialog')).toContainText('Opening another document will discard drafts');
  await page.getByRole('button', { name: 'Keep working' }).click();
  await expect(draft).toHaveValue('The library closes every day at 6 p.m.');
  await draft.fill('Line 1\nLine 2');
  await expect(page.locator('#pp-comparison-notes')).toContainText('one paragraph');
  await expect(page.getByRole('button', { name: 'Accept edit' })).toBeDisabled();
});
