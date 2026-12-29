import { invoke, isTauri } from '@tauri-apps/api/core';
import { open, save } from '@tauri-apps/plugin-dialog';
import { askDiscard, bytesLabel, escape, icon } from './ui';
import { ParaphrasePreview } from './paraphrase-preview';
import { revisionEdits } from './revision-diff';
import './paraphrase.css';

type Finding = { code: string; label: string; message: string; excerpts?: string[] };
type SuggestionKind = 'copyedit' | 'structural';
type SentenceReview = {
  original: string;
  revised: string;
  kind: SuggestionKind | 'unchanged';
  reason?: 'rule' | 'format';
};
type ParserStatus = 'used' | 'unavailable';
type Suggestion = { text: string; similarity: Similarity; suggestionKind?: SuggestionKind; sentenceReview?: SentenceReview[]; parserStatus?: ParserStatus };
type BulkSuggestion = { paragraphId: string; text: string; suggestionKind: SuggestionKind };
type BulkSuggestionResult = BulkSuggestion[] | { suggestions: BulkSuggestion[]; parserStatus?: ParserStatus };
type Paragraph = { id: string; text: string; editable: boolean; reason?: string; findings: Finding[]; suggestionAvailable?: boolean; suggestionKind?: SuggestionKind; formatLimited?: boolean };
type Opened = { sessionId: string; name: string; path: string; paragraphs: Paragraph[] };
type Similarity = { score: number; protectedDetailsMatch?: boolean; notes?: string[] };
type SuggestionNotice = { kind: 'ready' | 'unchanged' | 'error'; text: string };
type Draft = {
  text: string;
  comparison?: { text: string; similarity: Similarity };
  comparisonError?: { text: string; message: string };
  suggestionNotice?: SuggestionNotice;
  sentenceReview?: SentenceReview[];
  sentencePage?: number;
};
type Busy = 'opening' | 'suggesting' | 'revising' | 'exporting';
type ParagraphFilter = 'all' | 'flagged' | 'suggestions' | 'structural';
type ReviewScope = ParagraphFilter | 'accepted';
type PageAsset = { base64: string; markerPrefix: string };
type PageStatus = { page: number; pages: number; zoom: number };

const PAGE_SIZE = 40;
const SENTENCE_PAGE_SIZE = 25;
const MAX_TEXT_BYTES = 64 * 1024;
const MAX_EXPORT_TEXT_BYTES = 4 * 1024 * 1024;
const encode = new TextEncoder();

function draftProblem(text: string) {
  if (!text.trim()) return 'Enter a paragraph before accepting it.';
  if (/[\u0000-\u001f\u007f-\u009f]/u.test(text)) return 'Keep the draft to one paragraph without line breaks, tabs, or control characters.';
  if (encode.encode(text).length > MAX_TEXT_BYTES) return 'This paragraph exceeds the 64 KB limit.';
  return '';
}

/** Excerpts are literal; HTML from imported documents and findings is never trusted. */
function markedText(paragraph: Paragraph) {
  const excerpts = new Set(paragraph.findings.flatMap(f => f.excerpts ?? []).filter(Boolean));
  const ranges: [number, number][] = [];
  for (const excerpt of excerpts) {
    let at = paragraph.text.indexOf(excerpt);
    while (at !== -1) {
      ranges.push([at, at + excerpt.length]);
      at = paragraph.text.indexOf(excerpt, at + excerpt.length);
    }
  }
  const merged: [number, number][] = [];
  for (const range of ranges.sort((a, b) => a[0] - b[0])) {
    const previous = merged[merged.length - 1];
    if (previous && previous[1] >= range[0]) previous[1] = Math.max(previous[1], range[1]);
    else merged.push(range);
  }
  let result = '';
  let start = 0;
  for (const [a, b] of merged) {
    result += escape(paragraph.text.slice(start, a)) + '<mark title="Style finding">' + escape(paragraph.text.slice(a, b)) + '</mark>';
    start = b;
  }
  return result + escape(paragraph.text.slice(start));
}

function countLabel(count: number, one: string, many = one + 's') {
  return `${count.toLocaleString()} ${count === 1 ? one : many}`;
}

const suggestionLabels = { structural: 'Structural rewrite', copyedit: 'Copyedit' };
const suggestionDescriptions = {
  structural: 'Changes how the ideas are arranged or how the sentences are built.',
  copyedit: 'Simplifies individual phrases while keeping the sentence structure.',
};
function parserMessage(status?: ParserStatus) {
  if (status === 'used') return ' Local spaCy checked sentence structure.';
  if (status === 'unavailable') return ' Local spaCy is unavailable. Inkwell used the built-in rules. Install spaCy and its English model to enable assistance.';
  return '';
}

export class ParaphraseStudio {
  private doc: Opened | null = null;
  private numbered: { paragraph: Paragraph; number: number }[] = [];
  private flagged = 0;
  private suggestible = 0;
  private structuralCount = 0;
  private selected: string | null = null;
  private filter: ParagraphFilter = 'all';
  private pageIndex = 0;
  private drafts = new Map<string, Draft>();
  private accepted = new Map<string, string>();
  private exported = new Map<string, string>();
  private busy: Busy | null = null;
  private parserAssisted = false;
  private comparisonTimer = 0;
  private message = '';
  private messageIsError = false;
  private byParagraph = new Map<string, { paragraph: Paragraph; number: number }>();
  private view: 'page' | 'list' = 'page';
  private preview: ParaphrasePreview | null = null;
  private previewState: 'idle' | 'loading' | 'ready' | 'failed' = 'idle';
  private pageStatus: PageStatus = { page: 1, pages: 0, zoom: 100 };
  private reviewScope: ReviewScope = 'flagged';
  private unrenderedEdits = new Set<string>();
  private renderedReview: { element: HTMLDetailsElement; rows: SentenceReview[]; page: number } | null = null;

  constructor(private root: HTMLElement) {
    root.classList.add('paraphrase');
    this.renderWelcome();
    root.addEventListener('click', event => {
      const button = (event.target as Element).closest<HTMLButtonElement>('button[data-pp-action]');
      if (!button || button.disabled) return;
      void this.action(button.dataset.ppAction!, button.dataset.paragraphId);
    });
    root.addEventListener('input', event => {
      const input = event.target as HTMLTextAreaElement;
      if (input.id !== 'pp-draft' || this.busy) return;
      const paragraph = this.current();
      if (!paragraph?.editable) return;
      const draft = this.draftFor(paragraph);
      draft.text = input.value;
      delete draft.comparisonError;
      delete draft.suggestionNotice;
      this.updateReview();
      this.queueCompare();
    });
    root.addEventListener('change', event => {
      if (event.target instanceof HTMLInputElement && event.target.id === 'pp-parser-assisted') {
        if (!this.busy) this.parserAssisted = event.target.checked;
        return;
      }
      const input = event.target as HTMLSelectElement;
      if (input.id === 'pp-review-scope' && ['all', 'flagged', 'suggestions', 'structural', 'accepted'].includes(input.value)) {
        this.reviewScope = input.value as ReviewScope;
        this.updateNavigation();
      }
    });
    window.addEventListener('keydown', event => {
      if (root.hidden || !(event.ctrlKey || event.metaKey) || document.querySelector('dialog[open]')) return;
      if (event.key.toLowerCase() === 'o') { event.preventDefault(); void this.openDocument(); }
      if (event.key.toLowerCase() === 's') { event.preventDefault(); void this.exportDocument(); }
    });
  }

  hasUnsavedWork() {
    return this.isExportDirty() || [...this.drafts].some(([id, draft]) => {
      const paragraph = this.byParagraph.get(id)?.paragraph;
      return paragraph && draft.text !== (this.accepted.get(id) ?? paragraph.text);
    });
  }

  private isExportDirty() {
    return this.accepted.size !== this.exported.size ||
      [...this.accepted].some(([id, text]) => this.exported.get(id) !== text);
  }

  private hasExistingEdit(paragraph: Paragraph) {
    const draft = this.drafts.get(paragraph.id);
    return this.accepted.has(paragraph.id) || (draft !== undefined && draft.text !== paragraph.text);
  }

  private byId<T extends HTMLElement = HTMLElement>(id: string) {
    return this.root.querySelector<T>(`#${id}`);
  }

  private current() {
    return this.selected ? this.byParagraph.get(this.selected)?.paragraph : undefined;
  }

  private draftFor(paragraph: Paragraph) {
    let draft = this.drafts.get(paragraph.id);
    if (!draft) {
      draft = { text: this.accepted.get(paragraph.id) ?? paragraph.text };
      this.drafts.set(paragraph.id, draft);
    }
    return draft;
  }

  private renderWelcome() {
    this.root.innerHTML = `
      <div class="pp-welcome">
        <div class="pp-intro">
          <span class="eyebrow">${icon('FileText', 15)} LOCAL WORD EDITING</span>
          <h1>Traditional<br><em>Paraphraser.</em></h1>
          <p>Find stiff phrases, repeated openings, and long sentences. Review each paragraph, make it clearer, and approve the edits you want to keep.</p>
          <button id="pp-open" class="button primary" data-pp-action="open">${icon('FolderOpen', 17)} Open Word document</button>
          <small>.DOCX · English text</small>
        </div>
        <aside class="pp-demo" aria-label="Example style finding">
          <div class="pp-demo-top">${icon('Eye', 16)} <span>A CLOSER LOOK</span><span>01 / 01</span></div>
          <div class="pp-demo-sheet">
            <span class="pp-finding-tag">${icon('TriangleAlert', 13)} Wordy opener</span>
            <p><mark>It is worth noting that</mark> the library closes at 6 p.m.</p>
            <div class="pp-demo-rule"></div>
            <span class="eyebrow">SUGGESTED EDIT</span>
            <p>The library closes at 6 p.m.</p>
          </div>
          <p class="pp-demo-caption">The wording changes. The closing time stays.</p>
        </aside>
        <div class="pp-welcome-note">${icon('ShieldCheck', 17)} <p>Processing stays on your device. Flags identify writing habits for review; they cannot tell who wrote the text. Your original Word file stays intact.</p></div>
        <p id="pp-status" class="pp-status" role="status" aria-live="polite" hidden></p>
      </div>`;
    this.updateChrome();
  }

  private renderWorkspace() {
    const doc = this.doc!;
    this.root.innerHTML = `
      <div class="pp-workspace">
        <div class="pp-toolbar">
          <div class="pp-doc-title"><span class="pp-doc-icon">${icon('FileText', 22)}</span><div>
            <span class="eyebrow">TRADITIONAL PARAPHRASER</span>
            <h1 title="${escape(doc.name)}">${escape(doc.name)}</h1>
            <p id="pp-file-state"></p>
          </div></div>
          <div class="pp-toolbar-actions">
            <button id="pp-open" class="button secondary compact" data-pp-action="open">${icon('FolderOpen', 17)} Open another</button>
            <button id="pp-revise-all" class="button secondary compact" data-pp-action="revise-all" title="Apply available offline suggestions throughout this document">${icon('CheckCheck', 17)} Revise all paragraphs</button>
            <button id="pp-export" class="button primary compact" data-pp-action="export">${icon('ArrowDownToLine', 17)} Export DOCX</button>
          </div>
        </div>
        <div class="pp-ribbon" aria-label="Document review controls">
          <div class="pp-view-tabs" role="group" aria-label="Document view">
            <button data-pp-action="view-page" aria-pressed="true">${icon('FileText', 15)} Page view</button>
            <button data-pp-action="view-list" aria-pressed="false">${icon('Layers', 15)} Paragraph list</button>
          </div>
          <label class="pp-parser-toggle" title="Checks sentence structure with a local spaCy installation.">
            <input id="pp-parser-assisted" type="checkbox" aria-describedby="pp-parser-description" ${this.parserAssisted ? 'checked' : ''}>
            <span>Use spaCy offline</span>
            <span id="pp-parser-description" hidden>Checks sentence structure with a local spaCy installation. Uses built-in rules if spaCy is unavailable.</span>
          </label>
          <div class="pp-review-nav" role="group" aria-label="Jump between paragraphs">
            <label for="pp-review-scope">Find</label>
            <select id="pp-review-scope" aria-label="Find paragraphs">
              <option value="all" ${this.reviewScope === 'all' ? 'selected' : ''}>All paragraphs (${this.numbered.length})</option>
              <option value="flagged" ${this.reviewScope === 'flagged' ? 'selected' : ''}>Flagged (${this.flagged})</option>
              <option value="structural" ${this.reviewScope === 'structural' ? 'selected' : ''}>Structural rewrites (${this.structuralCount})</option>
              <option value="suggestions" ${this.reviewScope === 'suggestions' ? 'selected' : ''}>Suggestions (${this.suggestible})</option>
              <option value="accepted">Accepted (0)</option>
            </select>
            <button class="icon-button" data-pp-action="review-prev" aria-label="Previous review paragraph" title="Previous review paragraph">${icon('ChevronLeft', 17)}</button>
            <button class="icon-button" data-pp-action="review-next" aria-label="Next review paragraph" title="Next review paragraph">${icon('ChevronRight', 17)}</button>
          </div>
        </div>
        <div class="pp-grid" id="pp-grid">
          <section class="pp-page-pane" id="pp-page-pane" aria-label="Word page preview">
            <div class="pp-page-hint">${icon('CircleHelp', 15)} <span>Click a paragraph to review it. Red marks show style findings; green marks show accepted edits.</span></div>
            <div class="pp-page-content">
              <p id="pp-page-message" role="status" class="pp-page-message">Preparing document pages…</p>
              <div id="pp-page-preview" class="pp-page-preview" tabindex="0" aria-label="Document pages" inert></div>
            </div>
            <div class="pp-page-controls" aria-label="Page navigation and zoom">
              <div>
                <button class="icon-button" data-pp-action="page-prev" aria-label="Previous page">${icon('ChevronLeft', 17)}</button>
                <span id="pp-page-number">Pages</span>
                <button class="icon-button" data-pp-action="page-next" aria-label="Next page">${icon('ChevronRight', 17)}</button>
              </div>
              <div>
                <button class="icon-button" data-pp-action="zoom-out" aria-label="Zoom out">${icon('Minus', 15)}</button>
                <span id="pp-page-zoom">100%</span>
                <button class="icon-button" data-pp-action="zoom-in" aria-label="Zoom in">${icon('Plus', 15)}</button>
                <button class="text-button" data-pp-action="zoom-fit" aria-label="Fit page width">Fit width</button>
              </div>
            </div>
          </section>
          <section class="pp-source" id="pp-list-pane" aria-label="Original document paragraphs" hidden>
            <div class="pp-source-header${this.structuralCount ? ' has-structural-filter' : ''}">
              <div><h2>Original text</h2><p>Choose a paragraph to review.</p></div>
              <div class="pp-filters" role="group" aria-label="Show paragraphs">
                <button data-pp-action="all" aria-pressed="true">All</button>
                <button data-pp-action="flagged" aria-pressed="false">Flagged <span>${this.flagged.toLocaleString()}</span></button>
                ${this.suggestible ? `<button data-pp-action="suggestions" aria-pressed="false">Suggestions <span>${this.suggestible.toLocaleString()}</span></button>` : ''}
                ${this.structuralCount ? `<button data-pp-action="structural" aria-pressed="false">Structural rewrites <span>${this.structuralCount.toLocaleString()}</span></button>` : ''}
              </div>
            </div>
            <p class="pp-finding-note">${icon('CircleHelp', 15)} Red marks show style findings for the original text. They don’t identify an author.</p>
            <div id="pp-paragraphs" class="pp-paragraphs"></div>
            <div id="pp-paging" class="pp-paging"></div>
          </section>
          <section class="pp-inspector" id="pp-inspector" aria-label="Paragraph review"></section>
        </div>
        <footer class="pp-footer">
          <p id="pp-status" class="pp-status" role="status" aria-live="polite" hidden></p>
          <p class="pp-format-note">${icon('ShieldCheck', 14)} Page preview may differ from Word. Export keeps the original formatting and applies accepted text only.</p>
        </footer>
      </div>`;
    this.renderParagraphs();
    this.renderInspector();
    this.showView();
    this.updateChrome();
    void this.loadPreview(doc);
  }

  private async loadPreview(doc: Opened) {
    if (this.previewState === 'loading' || this.previewState === 'ready') return;
    this.previewState = 'loading';
    const message = this.byId('pp-page-message')!;
    message.textContent = 'Preparing document pages…';
    message.hidden = false;
    this.updateNavigation();
    try {
      const asset = await invoke<PageAsset>('paraphrase_preview', { sessionId: doc.sessionId });
      if (this.doc !== doc) return;
      const preview = new ParaphrasePreview(this.byId('pp-page-preview')!);
      this.preview = preview;
      preview.onSelect = id => {
        if (!this.busy && this.byParagraph.has(id)) this.select(id, false);
      };
      preview.onStatus = status => {
        if (this.preview !== preview) return;
        this.pageStatus = status;
        this.updateNavigation();
        this.showLocation();
      };
      await preview.render(asset, doc.paragraphs);
      if (this.doc !== doc || this.preview !== preview) return;
      this.previewState = 'ready';
      this.accepted.forEach((text, id) => this.updatePageEdit(id, text));
      preview.select(this.selected, this.view === 'page');
      message.hidden = true;
      this.showView();
    } catch {
      if (this.doc !== doc) return;
      this.preview?.destroy();
      this.preview = null;
      this.previewState = 'failed';
      const wasPage = this.view === 'page';
      this.view = 'list';
      this.showView();
      if (wasPage) this.setMessage('The page preview couldn’t open. You can still review and export edits in the paragraph list.');
    }
    this.updateNavigation();
    this.showLocation();
  }

  private showView() {
    this.byId('pp-grid')?.classList.toggle('is-page-view', this.view === 'page');
    this.byId('pp-page-pane')!.hidden = this.view !== 'page';
    this.byId('pp-list-pane')!.hidden = this.view !== 'list';
    for (const view of ['page', 'list']) {
      this.root.querySelector(`[data-pp-action="view-${view}"]`)?.setAttribute('aria-pressed', String(this.view === view));
    }
    if (this.view === 'page' && this.previewState === 'ready') {
      this.preview?.refresh();
      this.preview?.select(this.selected, true);
    }
    this.updateNavigation();
    this.showLocation();
  }

  private matchesScope(paragraph: Paragraph, scope: ReviewScope) {
    switch (scope) {
      case 'all': return true;
      case 'structural': return this.hasSuggestion(paragraph) && paragraph.suggestionKind === 'structural';
      case 'suggestions': return this.hasSuggestion(paragraph);
      case 'accepted': return this.accepted.has(paragraph.id);
      case 'flagged': return paragraph.findings.length > 0;
    }
  }

  private reviewItems() {
    return this.numbered.filter(row => this.matchesScope(row.paragraph, this.reviewScope));
  }

  private updateNavigation() {
    if (!this.doc) return;
    const { page, pages, zoom } = this.pageStatus;
    const count = this.byId('pp-page-number');
    if (count) count.textContent = pages ? `Page ${page} of ${pages}` : 'Pages';
    const scale = this.byId('pp-page-zoom');
    if (scale) scale.textContent = `${zoom}%`;
    const scope = this.byId<HTMLSelectElement>('pp-review-scope');
    if (scope) {
      scope.disabled = !!this.busy;
      scope.querySelector<HTMLOptionElement>('option[value="accepted"]')!.text = `Accepted (${this.accepted.size})`;
    }
    const reviewCount = { all: this.numbered.length, accepted: this.accepted.size, suggestions: this.suggestible, structural: this.structuralCount, flagged: this.flagged }[this.reviewScope];
    const paragraph = this.current();
    const onlyCurrent = reviewCount === 1 && paragraph && this.matchesScope(paragraph, this.reviewScope);
    const ready = this.previewState === 'ready';
    const states = {
      'page-prev': !ready || page <= 1,
      'page-next': !ready || page >= pages,
      'zoom-out': !ready,
      'zoom-in': !ready,
      'zoom-fit': !ready,
      'review-prev': !reviewCount || !!onlyCurrent,
      'review-next': !reviewCount || !!onlyCurrent,
    };
    Object.entries(states).forEach(([action, disabled]) => {
      const button = this.root.querySelector<HTMLButtonElement>(`[data-pp-action="${action}"]`);
      if (button) button.disabled = disabled || !!this.busy;
    });
    this.byId('pp-page-preview')?.toggleAttribute('inert', !ready || !!this.busy);
  }

  private showLocation() {
    const element = this.byId('pp-location');
    if (!element || !this.selected) return;
    const page = this.previewState === 'ready' ? this.preview?.pageOf(this.selected) : null;
    element.textContent = this.unrenderedEdits.has(this.selected) ? 'Accepted for export · preview keeps original wording' :
      page ? `Page ${page} · ${this.accepted.has(this.selected) ? 'Accepted edit' : 'Original text'}` :
      this.previewState === 'ready' ? 'This paragraph is available in the list.' : '';
    element.hidden = !element.textContent;
  }

  private updatePageEdit(id: string, text: string | null) {
    this.unrenderedEdits.delete(id);
    if (this.previewState === 'ready' && !this.preview?.update(id, text) && text !== null) {
      this.unrenderedEdits.add(id);
    }
    this.showLocation();
  }

  private moveReview(direction: number) {
    const items = this.reviewItems();
    if (!items.length) return;
    const index = items.findIndex(row => row.paragraph.id === this.selected);
    const next = index < 0 ? (direction > 0 ? 0 : items.length - 1) : (index + direction + items.length) % items.length;
    const paragraphId = items[next].paragraph.id;
    if (this.view === 'list') {
      if (!this.items().some(row => row.paragraph.id === paragraphId)) this.filter = 'all';
      const position = this.items().findIndex(row => row.paragraph.id === paragraphId);
      this.pageIndex = Math.floor(position / PAGE_SIZE);
      this.renderParagraphs();
    }
    this.select(paragraphId);
    if (this.view === 'list') this.byId('pp-paragraphs')?.querySelector('[aria-pressed="true"]')?.scrollIntoView({ block: 'nearest' });
  }

  private items() {
    const scope = this.filter;
    return scope === 'all' ? this.numbered : this.numbered.filter(row => this.matchesScope(row.paragraph, scope));
  }

  private hasSuggestion(paragraph: Paragraph) {
    return paragraph.editable && (paragraph.suggestionAvailable ?? !!paragraph.suggestionKind);
  }

  private pageItems() {
    return this.items().slice(this.pageIndex * PAGE_SIZE, (this.pageIndex + 1) * PAGE_SIZE);
  }

  private renderParagraphs() {
    const list = this.byId('pp-paragraphs');
    const paging = this.byId('pp-paging');
    if (!list || !paging) return;
    const items = this.items();
    const page = items.slice(this.pageIndex * PAGE_SIZE, (this.pageIndex + 1) * PAGE_SIZE);
    list.innerHTML = page.map(({ paragraph: p, number }) => {
      const suggestion = this.hasSuggestion(p) ? p.suggestionKind ? suggestionLabels[p.suggestionKind] : 'Suggestion available' : '';
      return `
      <button class="pp-paragraph${p.findings.length ? ' has-findings' : ''}" data-pp-action="select" data-paragraph-id="${escape(p.id)}" aria-pressed="${this.selected === p.id}" aria-label="Paragraph ${number}${p.findings.length ? `, ${countLabel(p.findings.length, 'style finding')}` : ''}${!p.editable ? ', read only' : suggestion ? `, ${suggestion.toLowerCase()}` : ''}">
        <span class="pp-paragraph-meta"><strong>Paragraph ${number}</strong>${p.findings.length ? `<span class="pp-finding-tag">${icon('TriangleAlert', 12)} ${countLabel(p.findings.length, 'finding')}</span>` : ''}${this.accepted.has(p.id) ? `<span class="pp-accepted">${icon('Check', 13)} Accepted</span>` : !p.editable ? '<span class="pp-read-only">Read only</span>' : suggestion ? `<span class="pp-suggestible${p.suggestionKind === 'structural' ? ' pp-structural' : ''}">${suggestion}</span>` : ''}</span>
        <span class="pp-original">${markedText(p)}</span>
      </button>`;
    }).join('') || `<div class="pp-no-paragraphs">${icon(this.filter === 'all' ? 'FileText' : 'CheckCheck', 27)}<p>${this.filter === 'flagged' ? 'No paragraphs with style findings.' : this.filter === 'suggestions' ? 'No automatic revisions are available. You can still make manual edits.' : this.filter === 'structural' ? 'No automatic structural rewrites are available.' : 'No readable paragraphs were found.'}</p></div>`;
    paging.hidden = items.length <= PAGE_SIZE;
    paging.innerHTML = `
      <button class="icon-button" aria-label="Previous paragraphs" data-pp-action="previous" ${this.pageIndex ? '' : 'disabled'}>${icon('ChevronLeft', 17)}</button>
      <span>${this.pageIndex * PAGE_SIZE + 1}–${this.pageIndex * PAGE_SIZE + page.length} of ${items.length.toLocaleString()}</span>
      <button class="icon-button" aria-label="Next paragraphs" data-pp-action="next" ${(this.pageIndex + 1) * PAGE_SIZE < items.length ? '' : 'disabled'}>${icon('ChevronRight', 17)}</button>`;
    this.root.querySelectorAll<HTMLButtonElement>('.pp-filters button').forEach(button => button.setAttribute('aria-pressed', String(button.dataset.ppAction === this.filter)));
  }

  private renderInspector() {
    const panel = this.byId('pp-inspector');
    if (!panel) return;
    const row = this.selected ? this.byParagraph.get(this.selected) : undefined;
    if (!row) {
      panel.innerHTML = `<div class="pp-selection-empty">${icon('FileText', 32)}<h2>Review a paragraph</h2><p>Select a paragraph from the original text to begin.</p></div>`;
      return;
    }
    const { paragraph, number } = row;
    const kind = this.hasSuggestion(paragraph) ? paragraph.suggestionKind : undefined;
    panel.innerHTML = `
      <div class="pp-inspector-heading">
        <span class="eyebrow">PARAGRAPH REVIEW</span>
        <h2>Paragraph ${number}</h2>
        <p id="pp-location" class="pp-location" hidden></p>
        <p>${paragraph.editable ? 'Review the findings and edit the draft before accepting it.' : 'This paragraph can be reviewed but will stay unchanged.'}</p>
      </div>
      <div class="pp-inspector-body">
        <details class="pp-original-detail"><summary>Original paragraph</summary><p>${markedText(paragraph)}</p></details>
        ${paragraph.findings.length ? `<ul class="pp-findings" aria-label="Style findings">${paragraph.findings.map(f => `<li>${icon('TriangleAlert', 15)}<div><strong>${escape(f.code === 'technical-term' ? f.excerpts?.[0] ?? f.label : f.label)}</strong><p>${escape(f.message)}</p></div></li>`).join('')}</ul>` : '<p class="pp-quiet">No style findings for this paragraph.</p>'}
        ${paragraph.editable ? `
          <div class="pp-draft-heading"><label for="pp-draft">Draft</label><button id="pp-suggest" class="button secondary compact" data-pp-action="suggest"></button></div>
          ${kind ? `<p class="pp-suggestion-type"><strong class="pp-suggestible${kind === 'structural' ? ' pp-structural' : ''}">${suggestionLabels[kind]}</strong> ${suggestionDescriptions[kind]}</p>` : ''}
          <p id="pp-suggestion-notice" class="pp-suggestion-notice" role="status" aria-atomic="true"></p>
          <textarea id="pp-draft" rows="5" aria-describedby="pp-suggestion-notice pp-draft-note pp-similarity-note" spellcheck="true"></textarea>
          <p id="pp-draft-note" class="pp-quiet">${paragraph.formatLimited ? 'This paragraph has mixed formatting. Keep changes within one consistently formatted passage.' : 'Edit the draft yourself or get a suggestion from the local writing rules.'}</p>
          <details id="pp-wording" class="pp-wording" hidden><summary>See wording changes</summary><ol id="pp-wording-changes"></ol></details>
          <details id="pp-sentence-review" class="pp-sentence-review" open hidden></details>
          <div class="pp-score-card">
            <div class="pp-score-heading"><strong>Original similarity</strong><span id="pp-score" aria-live="polite"></span></div>
            <meter id="pp-meter" min="0" max="100" value="100" aria-label="Text similarity to the original"></meter>
            <p id="pp-similarity-note">Compares wording. Read both versions to confirm the meaning.</p>
            <div id="pp-comparison-notes"></div>
          </div>
        ` : `<div class="pp-protected">${icon('ShieldCheck', 17)} <p>${escape(paragraph.reason || 'Editing is disabled to protect the formatting or content of this paragraph.')}</p></div>`}
      </div>
      ${paragraph.editable ? `
        <div class="pp-inspector-footer">
          <button id="pp-accept" class="button primary" data-pp-action="accept">${icon('Check', 17)} Accept edit</button>
          <div><button id="pp-reset" class="text-button" data-pp-action="reset">Discard draft</button><button id="pp-restore" class="text-button" data-pp-action="restore">${icon('RotateCcw', 15)} Restore original</button></div>
        </div>` : ''}`;
    const input = this.byId<HTMLTextAreaElement>('pp-draft');
    if (input) input.value = this.draftFor(paragraph).text;
    this.showLocation();
    this.updateReview();
    this.queueCompare();
  }

  private setMessage(message: string, error = false) {
    this.message = message;
    this.messageIsError = error;
    const status = this.byId('pp-status');
    if (!status) return;
    status.hidden = !message;
    status.textContent = message;
    status.classList.toggle('error', error);
  }

  private updateChrome() {
    const openButton = this.byId<HTMLButtonElement>('pp-open');
    const reviseButton = this.byId<HTMLButtonElement>('pp-revise-all');
    const parserToggle = this.byId<HTMLInputElement>('pp-parser-assisted');
    const exportButton = this.byId<HTMLButtonElement>('pp-export');
    const fileState = this.byId('pp-file-state');
    if (openButton) {
      openButton.disabled = !!this.busy;
      openButton.innerHTML = `${icon(this.busy === 'opening' ? 'LoaderCircle' : 'FolderOpen', 17)} ${this.busy === 'opening' ? 'Reading document…' : this.doc ? 'Open another' : 'Open Word document'}`;
    }
    if (reviseButton) {
      reviseButton.disabled = !!this.busy;
      reviseButton.innerHTML = `${icon(this.busy === 'revising' ? 'LoaderCircle' : 'CheckCheck', 17)} ${this.busy === 'revising' ? 'Revising paragraphs…' : 'Revise all paragraphs'}`;
    }
    if (parserToggle) parserToggle.disabled = !!this.busy;
    if (exportButton) {
      exportButton.disabled = !!this.busy || !this.accepted.size;
      exportButton.innerHTML = `${icon(this.busy === 'exporting' ? 'LoaderCircle' : 'ArrowDownToLine', 17)} ${this.busy === 'exporting' ? 'Exporting…' : 'Export DOCX'}`;
    }
    if (fileState) {
      const accepted = this.accepted.size;
      const state = accepted ? this.isExportDirty() ? 'Ready to export' : 'Exported' : 'Original text';
      fileState.textContent = `${countLabel(this.numbered.length, 'paragraph')} · ${countLabel(accepted, 'accepted edit')} · ${state}`;
    }
    if (this.doc) {
      this.root.querySelectorAll<HTMLButtonElement>('.pp-filters button,.pp-paragraph').forEach(button => {
        button.disabled = !!this.busy;
      });
      for (const name of ['previous', 'next']) {
        const button = this.root.querySelector<HTMLButtonElement>(`[data-pp-action="${name}"]`);
        if (button) button.disabled = !!this.busy || (name === 'previous' ? this.pageIndex === 0 : (this.pageIndex + 1) * PAGE_SIZE >= this.items().length);
      }
    }
    this.updateReview();
    this.setMessage(this.message, this.messageIsError);
    this.updateNavigation();
  }

  private updateReview() {
    const paragraph = this.current();
    const input = this.byId<HTMLTextAreaElement>('pp-draft');
    if (!paragraph?.editable || !input) return;
    const draft = this.draftFor(paragraph);
    const pending = draft.text !== (this.accepted.get(paragraph.id) ?? paragraph.text);
    const validation = draftProblem(draft.text);
    const error = draft.comparisonError?.text === draft.text ? draft.comparisonError.message : '';
    const comparison = draft.text === paragraph.text ? { score: 100 } :
      draft.comparison?.text === draft.text ? draft.comparison.similarity : undefined;

    input.readOnly = !!this.busy;
    input.setAttribute('aria-invalid', String(!!validation));
    const suggest = this.byId<HTMLButtonElement>('pp-suggest')!;
    suggest.disabled = !!this.busy;
    const checkLabel = this.parserAssisted ? 'Checking with spaCy…' : 'Checking rules…';
    suggest.innerHTML = `${icon(this.busy === 'suggesting' ? 'LoaderCircle' : 'ArrowLeftRight', 15)} ${this.busy === 'suggesting' ? checkLabel : pending ? 'Replace with suggestion' : 'Suggest revision'}`;
    const notice = this.byId('pp-suggestion-notice')!;
    const noticeText = draft.suggestionNotice?.text ?? '';
    notice.dataset.kind = draft.suggestionNotice?.kind ?? '';
    if (notice.textContent !== noticeText) notice.textContent = noticeText;
    const wording = this.byId<HTMLDetailsElement>('pp-wording')!;
    const showChanges = draft.suggestionNotice?.kind === 'ready';
    wording.hidden = !showChanges;
    if (showChanges && noticeText) {
      const changes = revisionEdits(paragraph.text, draft.text);
      const snippet = (text: string) => escape(text.length > 160 ? `${text.slice(0, 157)}…` : text.trim() || (text ? 'Space' : '—'));
      this.byId('pp-wording-changes')!.innerHTML = changes.slice(0, 8).map(edit => `<li><del>${snippet(edit.old)}</del><span aria-hidden="true"> → </span><ins>${snippet(edit.revised)}</ins></li>`).join('') +
        (changes.length > 8 ? '<li>See the draft above for the remaining changes.</li>' : '');
    } else {
      wording.open = false;
      this.byId('pp-wording-changes')!.replaceChildren();
    }
    this.renderSentenceReview(draft);
    const accept = this.byId<HTMLButtonElement>('pp-accept')!;
    accept.disabled = !!this.busy || !!validation || !comparison || !pending || draft.text === paragraph.text;
    this.byId<HTMLButtonElement>('pp-reset')!.disabled = !!this.busy || !pending;
    this.byId<HTMLButtonElement>('pp-restore')!.disabled = !!this.busy || !this.accepted.has(paragraph.id);
    const score = this.byId('pp-score')!;
    score.textContent = validation || error ? 'Unavailable' : comparison ? `${comparison.score}%` : 'Comparing…';
    const meter = this.byId<HTMLMeterElement>('pp-meter')!;
    meter.hidden = !comparison || !!validation;
    meter.value = comparison?.score ?? 0;
    let notes = '';
    if (validation || error) notes = `<p class="pp-review-warning">${escape(validation || error)}</p>${error && !validation ? '<button class="text-button" data-pp-action="retry-comparison">Retry comparison</button>' : ''}`;
    else if (comparison) {
      if (comparison.protectedDetailsMatch === false) {
        notes = '<p class="pp-review-warning">Check numbers, names, or other factual details before accepting.</p>';
      }
      if (comparison.notes?.length) notes += `<ul class="pp-score-notes">${comparison.notes.map(n => `<li>${escape(n)}</li>`).join('')}</ul>`;
    }
    this.byId('pp-comparison-notes')!.innerHTML = notes;
  }

  private renderSentenceReview(draft: Draft) {
    const detail = this.byId<HTMLDetailsElement>('pp-sentence-review')!;
    const rows = draft.sentenceReview;
    detail.hidden = !rows?.length;
    if (!rows?.length) {
      if (this.renderedReview?.element === detail) this.renderedReview = null;
      detail.replaceChildren();
      return;
    }
    const page = draft.sentencePage ?? 0;
    const previous = this.renderedReview;
    if (previous?.element === detail && previous.rows === rows && previous.page === page) return;
    const counts = { structural: 0, copyedit: 0, unchanged: 0 };
    rows.forEach(row => counts[row.kind] += 1);
    const start = page * SENTENCE_PAGE_SIZE;
    const end = Math.min(start + SENTENCE_PAGE_SIZE, rows.length);
    detail.innerHTML = `
      <summary>Sentence review <span>${countLabel(rows.length, 'sentence')} checked</span></summary>
      <p class="pp-sentence-counts">${counts.structural.toLocaleString()} structural · ${counts.copyedit.toLocaleString()} copyedits · ${counts.unchanged.toLocaleString()} unchanged</p>
      <div class="pp-sentence-help">
        <p class="pp-sentence-hint">These are the results of the last pass. The labels describe editing changes only.</p>
        ${counts.unchanged ? '<button type="button" class="text-button" data-pp-action="edit-draft">Edit draft</button>' : ''}
      </div>
      <ol start="${start + 1}">${rows.slice(start, end).map((row, i) => `
        <li>
          <div class="pp-sentence-label"><strong>Sentence ${start + i + 1}</strong><span class="pp-sentence-chip" data-kind="${row.kind}">${row.kind === 'unchanged' ? 'Unchanged' : suggestionLabels[row.kind]}</span></div>
          <p>${row.kind === 'unchanged' ? '' : '<strong>Original:</strong> '}${escape(row.original)}</p>
          ${row.kind === 'unchanged'
            ? `<p class="pp-sentence-reason">${row.reason === 'format' ? 'The revision crossed Word formatting boundaries.' : 'The local rules found no safe revision.'}</p>`
            : `<p><strong>Suggestion:</strong> ${escape(row.revised)}</p>`}
        </li>`).join('')}</ol>
      ${rows.length > SENTENCE_PAGE_SIZE ? `<div class="pp-paging" aria-label="Sentence review pages">
        <button class="icon-button" aria-label="Previous reviewed sentences" data-pp-action="sentences-prev" ${page > 0 ? '' : 'disabled'}>${icon('ChevronLeft', 16)}</button>
        <span>${start + 1}–${end} of ${rows.length.toLocaleString()}</span>
        <button class="icon-button" aria-label="Next reviewed sentences" data-pp-action="sentences-next" ${end < rows.length ? '' : 'disabled'}>${icon('ChevronRight', 16)}</button>
      </div>` : ''}`;
    this.renderedReview = { element: detail, rows, page };
  }

  private queueCompare() {
    window.clearTimeout(this.comparisonTimer);
    const doc = this.doc;
    const paragraph = this.current();
    if (!doc || !paragraph?.editable) return;
    const draft = this.draftFor(paragraph);
    const text = draft.text;
    if (paragraph.text === text || draftProblem(text) || draft.comparison?.text === text) return;
    this.comparisonTimer = window.setTimeout(async () => {
      const stillCurrent = () => this.doc === doc && this.drafts.get(paragraph.id) === draft && draft.text === text;
      try {
        const similarity = await invoke<Similarity>('paraphrase_compare', { sessionId: doc.sessionId, paragraphId: paragraph.id, text });
        if (stillCurrent()) {
          draft.comparison = { text, similarity };
          delete draft.comparisonError;
        }
      } catch (error) {
        if (stillCurrent()) draft.comparisonError = { text, message: String(error) };
      }
      if (stillCurrent() && this.selected === paragraph.id) this.updateReview();
    }, 220);
  }

  private requireDesktop() {
    if (isTauri()) return true;
    this.setMessage('Open the Inkwell desktop app to work with Word files.', true);
    return false;
  }

  private async openDocument() {
    if (this.busy || !this.requireDesktop()) return;
    this.busy = 'opening';
    this.updateChrome();
    try {
      if (this.hasUnsavedWork() && !await askDiscard('Opening another document will discard drafts and accepted edits that haven’t been exported.')) return;
      const path = await open({ multiple: false, filters: [{ name: 'Word document', extensions: ['docx'] }] });
      if (typeof path !== 'string') return;
      this.setMessage('Reading paragraphs and checking writing patterns…');
      const doc = await invoke<Opened>('paraphrase_open', { path });
      window.clearTimeout(this.comparisonTimer);
      this.preview?.destroy();
      this.preview = null;
      this.previewState = 'idle';
      this.pageStatus = { page: 1, pages: 0, zoom: 100 };
      this.unrenderedEdits.clear();
      this.view = 'page';
      this.doc = doc;
      this.numbered = doc.paragraphs.map((paragraph, index) => ({ paragraph, number: index + 1 }));
      this.flagged = doc.paragraphs.filter(p => p.findings.length).length;
      this.suggestible = doc.paragraphs.filter(p => this.hasSuggestion(p)).length;
      this.structuralCount = doc.paragraphs.filter(p => this.matchesScope(p, 'structural')).length;
      this.reviewScope = this.structuralCount ? 'structural' : this.suggestible ? 'suggestions' : 'flagged';
      this.byParagraph = new Map(this.numbered.map(row => [row.paragraph.id, row]));
      this.drafts.clear();
      this.accepted.clear();
      this.exported.clear();
      this.pageIndex = 0;
      this.filter = 'all';
      const first = this.numbered.find(row => this.matchesScope(row.paragraph, 'structural')) ??
        this.numbered.find(row => row.paragraph.findings.length && this.hasSuggestion(row.paragraph)) ??
        this.numbered.find(row => this.hasSuggestion(row.paragraph)) ??
        this.numbered.find(row => row.paragraph.findings.length && row.paragraph.editable) ??
        this.numbered.find(row => row.paragraph.findings.length) ?? this.numbered[0];
      this.pageIndex = first ? Math.floor((first.number - 1) / PAGE_SIZE) : 0;
      this.selected = first?.paragraph.id ?? null;
      this.message = this.flagged ? `Review ${countLabel(this.flagged, 'flagged paragraph')} or select any paragraph to edit.` :
        doc.paragraphs.length ? 'No style findings. You can still select and edit an eligible paragraph.' : 'No readable paragraphs were found in this document.';
      this.messageIsError = false;
      this.renderWorkspace();
    } catch (error) {
      this.setMessage(String(error), true);
    } finally {
      this.busy = null;
      this.updateChrome();
    }
  }

  private async suggest() {
    const doc = this.doc;
    const paragraph = this.current();
    if (this.busy || !doc || !paragraph?.editable) return;
    const draft = this.draftFor(paragraph);
    this.busy = 'suggesting';
    delete draft.suggestionNotice;
    window.clearTimeout(this.comparisonTimer);
    this.setMessage('');
    this.updateChrome();
    let updated = false;
    try {
      const result = await invoke<Suggestion>('paraphrase_suggest', {
        sessionId: doc.sessionId, paragraphId: paragraph.id, ...(this.parserAssisted ? { parserAssisted: true } : {}),
      });
      const parser = parserMessage(result.parserStatus);
      draft.sentenceReview = result.sentenceReview;
      draft.sentencePage = 0;
      if (result.text === paragraph.text) {
        const explanation = result.sentenceReview?.some(row => row.reason === 'format')
          ? 'The available changes would cross Word formatting boundaries.'
          : 'The local rules found no safe change.';
        draft.suggestionNotice = { kind: 'unchanged', text: `No revision suggested. ${explanation} Your draft is unchanged, and you can still edit it.${parser}` };
        return;
      }
      if (result.text === draft.text) {
        draft.suggestionNotice = { kind: 'unchanged', text: `Your draft already matches the local suggestion.${parser}` };
        return;
      }
      const kind = result.suggestionKind;
      this.drafts.set(paragraph.id, {
        text: result.text,
        comparison: { text: result.text, similarity: result.similarity },
        sentenceReview: result.sentenceReview,
        suggestionNotice: { kind: 'ready', text: `${kind ? suggestionLabels[kind] : 'Suggestion'} added below. Read it alongside the original before accepting.${parser}` },
      });
      this.byId<HTMLTextAreaElement>('pp-draft')!.value = result.text;
      updated = true;
    } catch (error) {
      draft.suggestionNotice = { kind: 'error', text: `Couldn't suggest a revision. ${String(error)} Your draft is unchanged.` };
    } finally {
      this.busy = null;
      this.updateChrome();
      this.queueCompare();
      if (!this.root.hidden) {
        if (updated) {
          const input = this.byId<HTMLTextAreaElement>('pp-draft')!;
          input.setSelectionRange(0, 0);
          input.scrollTop = 0;
          input.focus({ preventScroll: true });
          input.scrollIntoView({ block: 'nearest' });
        } else {
          this.byId<HTMLButtonElement>('pp-suggest')?.focus({ preventScroll: true });
          this.byId('pp-suggestion-notice')?.scrollIntoView({ block: 'nearest' });
        }
      }
    }
  }

  private async exportDocument() {
    const doc = this.doc;
    if (!doc || !this.accepted.size || this.busy || !this.requireDesktop()) return;
    this.busy = 'exporting';
    this.updateChrome();
    try {
      const output = await save({
        defaultPath: doc.path.replace(/\.docx$/i, '') + '-revised.docx',
        filters: [{ name: 'Word document', extensions: ['docx'] }],
      });
      if (!output) return;
      const edits = [...this.accepted].map(([paragraphId, text]) => ({ paragraphId, text }));
      const result = await invoke<{ path: string; bytes: number; replacements: number }>('paraphrase_export', { sessionId: doc.sessionId, output, edits });
      this.exported = new Map(this.accepted);
      this.setMessage(`Saved ${countLabel(result.replacements, 'accepted edit')} · ${bytesLabel(result.bytes)} · ${result.path}`);
    } catch (error) {
      this.setMessage(String(error), true);
    } finally {
      this.busy = null;
      this.updateChrome();
    }
  }

  private async reviseAll() {
    const doc = this.doc;
    if (!doc || this.busy || !this.requireDesktop()) return;
    const excludeParagraphIds = doc.paragraphs.filter(p => this.hasExistingEdit(p)).map(p => p.id);
    this.busy = 'revising';
    this.setMessage(this.parserAssisted ? 'Checking paragraphs with local spaCy…' : 'Applying offline revisions…');
    this.updateChrome();
    try {
      const result = await invoke<BulkSuggestionResult>('paraphrase_suggest_all', {
        sessionId: doc.sessionId, excludeParagraphIds, ...(this.parserAssisted ? { parserAssisted: true } : {}),
      });
      const results = Array.isArray(result) ? result : result.suggestions;
      const parser = Array.isArray(result) ? '' : parserMessage(result.parserStatus);
      if (this.doc !== doc) return;
      let applied = 0;
      let exportBytes = [...this.accepted.values()].reduce((total, text) => total + encode.encode(text).length, 0);
      let exportLimit = false;
      let refreshInspector = false;
      for (const { paragraphId, text } of results) {
        const paragraph = this.byParagraph.get(paragraphId)?.paragraph;
        if (!paragraph?.editable || this.hasExistingEdit(paragraph) || draftProblem(text) || text === paragraph.text) continue;
        const size = encode.encode(text).length;
        if (exportBytes + size > MAX_EXPORT_TEXT_BYTES) {
          exportLimit = true;
          continue;
        }
        exportBytes += size;
        this.accepted.set(paragraphId, text);
        this.drafts.delete(paragraphId);
        this.updatePageEdit(paragraphId, text);
        applied += 1;
        if (this.selected === paragraphId) refreshInspector = true;
      }
      if (refreshInspector) this.renderInspector();
      this.renderParagraphs();
      const skipped = doc.paragraphs.length - applied;
      const existing = excludeParagraphIds.length ? ` Preserved ${countLabel(excludeParagraphIds.length, 'paragraph')} with existing edits or drafts.` : '';
      const limit = exportLimit ? ' Some revisions exceeded the export text limit.' : '';
      this.setMessage(`Applied ${countLabel(applied, 'offline revision')}. Skipped ${countLabel(skipped, 'paragraph')}.${existing}${limit}${parser}${applied ? ' Export DOCX to save a new copy.' : ''}`);
    } catch (error) {
      if (this.doc === doc) this.setMessage(`Couldn't apply offline revisions. ${String(error)}`, true);
    } finally {
      this.busy = null;
      this.updateChrome();
    }
  }

  private select(id: string | null, scroll = true) {
    this.preview?.select(id, scroll && this.view === 'page');
    if (this.selected === id) return;
    window.clearTimeout(this.comparisonTimer);
    this.selected = id;
    this.root.querySelectorAll<HTMLButtonElement>('.pp-paragraph').forEach(button => {
      button.setAttribute('aria-pressed', String(button.dataset.paragraphId === id));
    });
    this.renderInspector();
    this.updateNavigation();
  }

  private changeList(page: number, filter = this.filter) {
    this.filter = filter;
    this.pageIndex = page;
    const list = this.pageItems();
    if (!list.some(row => row.paragraph.id === this.selected)) this.select(list[0]?.paragraph.id ?? null);
    this.renderParagraphs();
    const scroll = this.byId('pp-paragraphs');
    if (scroll) scroll.scrollTop = 0;
    this.updateChrome();
  }

  private async action(action: string, id?: string) {
    if (this.busy) return;
    switch (action) {
      case 'open': return this.openDocument();
      case 'export': return this.exportDocument();
      case 'revise-all': return this.reviseAll();
      case 'suggest': return this.suggest();
      case 'view-page':
        this.view = 'page';
        this.showView();
        if (this.doc && this.previewState === 'failed') void this.loadPreview(this.doc);
        return;
      case 'view-list': {
        this.view = 'list';
        if (this.selected && !this.items().some(row => row.paragraph.id === this.selected)) this.filter = 'all';
        const position = this.items().findIndex(row => row.paragraph.id === this.selected);
        this.pageIndex = Math.max(0, Math.floor(position / PAGE_SIZE));
        this.renderParagraphs();
        this.showView();
        this.byId('pp-paragraphs')?.querySelector('[aria-pressed="true"]')?.scrollIntoView({ block: 'nearest' });
        return;
      }
      case 'page-prev': this.preview?.goToPage(this.pageStatus.page - 1); return;
      case 'page-next': this.preview?.goToPage(this.pageStatus.page + 1); return;
      case 'zoom-out': this.preview?.zoomBy(-.1); return;
      case 'zoom-in': this.preview?.zoomBy(.1); return;
      case 'zoom-fit': this.preview?.fit(); return;
      case 'review-prev': return this.moveReview(-1);
      case 'review-next': return this.moveReview(1);
      case 'select': if (id && this.byParagraph.has(id)) this.select(id); return;
      case 'all': case 'flagged': case 'suggestions': case 'structural': return this.changeList(0, action);
      case 'previous': return this.changeList(this.pageIndex - 1);
      case 'next': return this.changeList(this.pageIndex + 1);
    }
    const paragraph = this.current();
    if (!paragraph?.editable) return;
    const draft = this.draftFor(paragraph);
    switch (action) {
      case 'edit-draft':
        this.byId<HTMLTextAreaElement>('pp-draft')?.focus();
        return;
      case 'sentences-prev': case 'sentences-next':
        if (draft.sentenceReview?.length) {
          const last = Math.ceil(draft.sentenceReview.length / SENTENCE_PAGE_SIZE) - 1;
          draft.sentencePage = Math.min(last, Math.max(0, (draft.sentencePage ?? 0) + (action === 'sentences-next' ? 1 : -1)));
          this.renderSentenceReview(draft);
          const target = this.byId('pp-sentence-review')?.querySelector<HTMLButtonElement>(`[data-pp-action="${action}"]:enabled`);
          (target ?? this.byId('pp-sentence-review')?.querySelector('summary'))?.focus();
        }
        return;
      case 'retry-comparison':
        delete draft.comparisonError;
        this.updateReview();
        this.queueCompare();
        return;
      case 'accept':
        if (draftProblem(draft.text) || draft.text === paragraph.text || draft.comparison?.text !== draft.text) return;
        delete draft.suggestionNotice;
        this.accepted.set(paragraph.id, draft.text);
        this.updatePageEdit(paragraph.id, draft.text);
        this.setMessage('Edit accepted. Export DOCX to save the revised Word file.');
        this.renderParagraphs();
        break;
      case 'reset':
        this.drafts.delete(paragraph.id);
        this.renderInspector();
        this.setMessage('Draft discarded.');
        break;
      case 'restore':
        this.accepted.delete(paragraph.id);
        this.drafts.delete(paragraph.id);
        this.updatePageEdit(paragraph.id, null);
        if (!this.accepted.size) this.exported.clear();
        this.renderParagraphs();
        this.renderInspector();
        this.setMessage('Original paragraph restored in this session.');
        break;
    }
    this.updateChrome();
  }
}
