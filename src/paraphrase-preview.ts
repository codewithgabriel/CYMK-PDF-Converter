import { parseAsync, renderDocument } from 'docx-preview';
import { paginatePreview } from './pagination';
import { base64Bytes } from './ui';

type PreviewDocument = { base64: string; markerPrefix: string };
type ReviewParagraph = { id: string; text: string; editable: boolean; formatLimited?: boolean; findings: { excerpts?: string[] }[] };
type PageStatus = { page: number; pages: number; zoom: number };

type MappedParagraph = {
  node: HTMLParagraphElement;
  runs: { node: Text; original: string }[];
  editable: boolean;
  formatLimited: boolean;
};

const TRANSPARENT_PIXEL = 'data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7';
const INSET = 24;

/** Isolated, local flow preview. Review markers exist only in the preview document. */
export class ParaphrasePreview {
  onSelect: (id: string) => void = () => {};
  onStatus: (status: PageStatus) => void = () => {};

  private shadow: ShadowRoot;
  private viewport: HTMLDivElement;
  private pages: HTMLDivElement;
  private resize: ResizeObserver;
  private mapped = new Map<string, MappedParagraph>();
  private sections: HTMLElement[] = [];
  private sectionNumbers = new Map<HTMLElement, number>();
  private urls = new Set<string>();
  private active: string | null = null;
  private scale = 1;
  private naturalWidth = 816;
  private autoFit = true;
  private rendered = false;
  private ready = false;
  private alive = true;
  private revision = 0;
  private statusFrame = 0;
  private lastStatus = '';

  constructor(private host: HTMLElement) {
    this.shadow = host.shadowRoot ?? host.attachShadow({ mode: 'open' });
    this.shadow.innerHTML = `<style>
      :host{display:block;position:relative;min-width:0;min-height:0;background:#e8ede8}
      .viewport{position:absolute;inset:0;overflow:auto;overscroll-behavior:contain;color:#243b35}
      .pages{padding:${INSET}px;min-width:100%;box-sizing:border-box;width:max-content;transform-origin:top left}
      .pages .docx-wrapper{padding:0!important;background:transparent!important;gap:20px!important;display:flex!important;flex-direction:column!important;align-items:center!important}
      .pages section.docx{background:#fff;width:8.5in;min-height:11in;padding:1in;box-shadow:0 2px 9px #21372a24,0 0 0 1px #263c2317!important;margin:0!important}
      .pages a{color:inherit;text-decoration:inherit;cursor:inherit}
      [data-pp-paragraph-id]{cursor:pointer;outline-offset:2px}
      [data-pp-paragraph-id]:hover{outline:1px solid #b2c5b2}
      [data-pp-paragraph-id]:focus-visible,[data-pp-paragraph-id].pp-page-selected{outline:2px solid #577c63;outline-offset:3px}
      .pp-page-flagged{box-shadow:-3px 0 0 #bb544d;background-color:#fdf0ec}
      .pp-page-accepted{box-shadow:-3px 0 0 #608366;background-color:#edf4e9}
      .pp-page-mark{color:inherit;background:#f7d4ce;border-radius:2px;text-decoration:underline dotted #ad4c42;text-underline-offset:.19em}
      .pp-page-accepted .pp-page-mark{background:transparent;text-decoration:none}
      [data-pp-preview-marker]{display:none!important}
    </style><div class="viewport"><div class="pages"></div></div>`;
    this.viewport = this.shadow.querySelector('.viewport')!;
    this.pages = this.shadow.querySelector('.pages')!;
    this.resize = new ResizeObserver(() => this.refresh());
    this.resize.observe(host);
    this.viewport.addEventListener('scroll', () => this.queueStatus(), { passive: true });
    this.pages.addEventListener('click', event => {
      const paragraph = this.eventParagraph(event);
      const selection = (this.shadow as ShadowRoot & { getSelection?: () => Selection | null }).getSelection?.() ?? window.getSelection();
      if (paragraph && (selection?.isCollapsed ?? true)) {
        this.onSelect(paragraph);
      }
    });
    this.pages.addEventListener('keydown', event => {
      if (event.key !== 'Enter' && event.key !== ' ') return;
      const paragraph = this.eventParagraph(event);
      if (!paragraph) return;
      event.preventDefault();
      this.onSelect(paragraph);
    });
  }

  async render(document: PreviewDocument, paragraphs: readonly ReviewParagraph[]) {
    const revision = ++this.revision;
    const current = () => this.alive && revision === this.revision;
    this.clear();
    const options = {
      className: 'docx',
      inWrapper: true,
      breakPages: true,
      ignoreLastRenderedPageBreak: false,
      renderAltChunks: false,
      renderComments: false,
      renderChanges: false,
    };
    const parsed = await parseAsync(base64Bytes(document.base64), options);
    if (!current()) return;

    // Keep assets local, reuse identical embedded resources, and own their URLs.
    // docx-preview loads pictures, numbering artwork and fonts through this method.
    const toUrl = parsed.blobToURL.bind(parsed) as (blob: Blob, path?: string) => string | null;
    const cached = new Map<string, string>();
    parsed.blobToURL = (blob: Blob, path?: string) => {
      if (!current() || !blob) return null;
      if (path && cached.has(path)) return cached.get(path)!;
      const url = toUrl(blob, path);
      if (url?.startsWith('blob:')) {
        this.urls.add(url);
        if (path) cached.set(path, url);
      }
      return url;
    };
    const loadImage = parsed.loadDocumentImage.bind(parsed) as (...args: unknown[]) => Promise<string | null>;
    parsed.loadDocumentImage = async (...args: unknown[]) => await loadImage(...args) ?? TRANSPARENT_PIXEL;
    const nodes = await renderDocument(parsed, options);
    if (!current()) return;

    // Clean the rendered copy before attachment. The native preview already
    // strips external relationships; links and resource URLs are also inert here.
    const fragment = window.document.createDocumentFragment();
    fragment.append(...nodes);
    if (!fragment.querySelector('section.docx')) throw new Error('No document pages were rendered.');
    this.secureFragment(fragment);
    this.pages.append(fragment);
    await Promise.all(Array.from(this.pages.querySelectorAll('img')).map(image => image.decode().catch(() => {})));
    await window.document.fonts.ready;
    if (!current()) return;

    this.mapParagraphs(document.markerPrefix, paragraphs);
    this.rendered = true;
    this.refresh();
  }

  refresh() {
    if (!this.alive || !this.rendered || !this.host.clientWidth || !this.host.clientHeight) return;
    if (!this.ready) {
      // First measured layout happens unzoomed and only once the host is visible.
      // Subsequent edits reflow inside their page, retaining stable review jumps.
      paginatePreview(this.pages);
      this.sections = Array.from(this.pages.querySelectorAll<HTMLElement>('section.docx'));
      this.sectionNumbers = new Map(this.sections.map((page, i) => [page, i + 1]));
      this.naturalWidth = Math.max(1, this.pages.querySelector<HTMLElement>('.docx-wrapper')?.offsetWidth ?? 816);
      this.ready = true;
      if (this.autoFit) this.fit();
      this.select(this.active, true);
    } else if (this.autoFit) {
      this.fit();
    }
    this.queueStatus();
  }

  pageOf(id: string): number | null {
    const page = this.mapped.get(id)?.node.closest<HTMLElement>('section.docx');
    return page ? this.sectionNumbers.get(page) ?? null : null;
  }

  goToPage(page: number) {
    if (!Number.isFinite(page) || !this.sections.length) return;
    const index = Math.max(0, Math.min(this.sections.length - 1, Math.trunc(page) - 1));
    this.scrollTo(this.sections[index], false);
  }

  fit() {
    this.autoFit = true;
    this.zoom(Math.min(1, (this.viewport.clientWidth - INSET * 2) / this.naturalWidth));
  }

  zoomBy(delta: number) {
    if (!this.ready || !Number.isFinite(delta)) return;
    this.autoFit = false;
    this.zoom(this.scale + delta);
  }

  select(id: string | null, scroll = false) {
    if (this.active) {
      const previous = this.mapped.get(this.active)?.node;
      previous?.classList.remove('pp-page-selected');
      previous?.removeAttribute('aria-current');
    }
    this.active = id;
    const next = id ? this.mapped.get(id)?.node : undefined;
    next?.classList.add('pp-page-selected');
    next?.setAttribute('aria-current', 'true');
    if (next && scroll && this.ready) this.scrollTo(next, true);
  }

  /** Edit text nodes in equivalent-format runs, keeping the renderer's original elements. */
  update(id: string, replacement: string | null): boolean {
    const paragraph = this.mapped.get(id);
    if (!paragraph?.editable || !paragraph.runs.length) return false;
    if (replacement === null) {
      paragraph.runs.forEach(({ node, original }) => { node.data = original; });
    } else if (paragraph.formatLimited) {
      // The native export validator has already confirmed that the changed
      // span belongs to one Word formatting group. Preserve all other runs.
      const source = paragraph.runs.map(run => run.original).join('');
      const original = Array.from(source), revised = Array.from(replacement);
      let left = 0, right = 0;
      while (left < original.length && left < revised.length && original[left] === revised[left]) left++;
      while (right < original.length - left && right < revised.length - left && original[original.length - 1 - right] === revised[revised.length - 1 - right]) right++;
      const start = original.slice(0, left).join('').length;
      const end = source.length - original.slice(original.length - right).join('').length;
      const inserted = revised.slice(left, revised.length - right).join('');
      if (start === source.length && start === end) {
        paragraph.runs.forEach(({ node, original }, i) => { node.data = original + (i === paragraph.runs.length - 1 ? inserted : ''); });
        paragraph.node.classList.add('pp-page-accepted');
        this.queueStatus();
        return true;
      }
      let offset = 0, written = false;
      for (const { node, original } of paragraph.runs) {
        const next = offset + original.length;
        if (next <= start || offset > end || (offset === end && start !== end)) {
          node.data = original;
        } else {
          node.data = original.slice(0, Math.max(0, start - offset)) + (written ? '' : inserted) + original.slice(Math.min(original.length, Math.max(0, end - offset)));
          written = true;
        }
        offset = next;
      }
      if (!written) return false;
    } else {
      paragraph.runs.forEach(({ node }, i) => { node.data = i === 0 ? replacement : ''; });
    }
    paragraph.node.classList.toggle('pp-page-accepted', replacement !== null);
    this.queueStatus();
    return true;
  }

  destroy() {
    this.alive = false;
    this.revision++;
    this.resize.disconnect();
    cancelAnimationFrame(this.statusFrame);
    this.statusFrame = 0;
    this.clear();
    this.shadow.replaceChildren();
  }

  private clear() {
    this.mapped.clear();
    this.sections = [];
    this.sectionNumbers.clear();
    this.rendered = false;
    this.ready = false;
    this.lastStatus = '';
    this.scale = 1;
    this.autoFit = true;
    this.pages.style.removeProperty('zoom');
    this.pages.replaceChildren();
    this.viewport.scrollTop = 0;
    this.urls.forEach(url => URL.revokeObjectURL(url));
    this.urls.clear();
  }

  private eventParagraph(event: Event) {
    const target = event.target;
    return target instanceof Element ? target.closest<HTMLElement>('[data-pp-paragraph-id]')?.dataset.ppParagraphId : undefined;
  }

  private secureFragment(fragment: DocumentFragment) {
    const allowed = (url: string) => this.urls.has(url) || url === TRANSPARENT_PIXEL;
    fragment.querySelectorAll('script, iframe, object, embed, form, link').forEach(node => node.remove());
    fragment.querySelectorAll('[href], [src], [srcset], [style]').forEach(node => {
      for (const attr of Array.from(node.attributes)) {
        const name = attr.localName.toLowerCase();
        if (name.startsWith('on') || name === 'srcset') node.removeAttributeNode(attr);
        if ((name === 'href' || name === 'src') && (node.localName === 'a' || !allowed(attr.value))) node.removeAttributeNode(attr);
        if (name === 'style' && /url\s*\(|image-set\s*\(|@import|\\/i.test(attr.value)) node.removeAttributeNode(attr);
      }
    });
    fragment.querySelectorAll('style').forEach(style => {
      const css = style.textContent ?? '';
      style.textContent = css
        .replace(/@import\b[^;]*;/gi, '')
        .replace(/url\(\s*(['"]?)([^\s'")]+)\1\s*\)/gi, (token, _quote, url: string) => allowed(url) ? token : 'none');
    });
  }

  private mapParagraphs(prefix: string, paragraphs: readonly ReviewParagraph[]) {
    if (!prefix) return;
    const catalog = new Map(paragraphs.map(paragraph => [paragraph.id, paragraph]));
    const candidates = new Map<string, HTMLParagraphElement[]>();
    // Only paragraph-level markers from the native preview can map content. A
    // duplicate shouldn't silently pick one render (e.g. a repeated header).
    this.pages.querySelectorAll<HTMLSpanElement>('span[id]').forEach(marker => {
      if (!marker.id.startsWith(prefix)) return;
      const id = marker.id.slice(prefix.length);
      const node = marker.parentElement;
      if (!catalog.has(id) || !(node instanceof HTMLParagraphElement) || !node.closest('section.docx > article')) return;
      marker.setAttribute('data-pp-preview-marker', '');
      marker.removeAttribute('id');
      const matches = candidates.get(id);
      if (matches) matches.push(node);
      else candidates.set(id, [node]);
    });
    for (const [id, nodes] of candidates) {
      const paragraph = catalog.get(id)!;
      if (nodes.length !== 1) continue;
      const node = nodes[0];
      const original = node.textContent ?? '';
      node.dataset.ppParagraphId = id;
      // Tab only through flags; all other paragraphs remain reachable through
      // the text navigation and can be selected directly with the mouse.
      if (paragraph.findings.length) {
        node.classList.add('pp-page-flagged');
        node.tabIndex = 0;
        if (original === paragraph.text) markExcerpts(node, original, paragraph.findings.flatMap(f => f.excerpts ?? []));
      }
      const runs = textNodes(node).map(run => ({ node: run, original: run.data }));
      this.mapped.set(id, {
        node,
        runs,
        editable: paragraph.editable && original === paragraph.text && !node.querySelector('img, svg, br, a, math, p'),
        formatLimited: !!paragraph.formatLimited,
      });
    }
  }

  private scrollTo(node: HTMLElement, center: boolean) {
    const viewport = this.viewport.getBoundingClientRect();
    const rect = node.getBoundingClientRect();
    const offset = center ? Math.max(INSET, (viewport.height - rect.height) / 2) : INSET / 2;
    this.viewport.scrollTo({ top: this.viewport.scrollTop + rect.top - viewport.top - offset, behavior: 'instant' });
    this.queueStatus();
  }

  private zoom(value: number) {
    const next = Math.min(1.6, Math.max(.3, value));
    if (Math.abs(next - this.scale) < .002) return;
    const oldTop = this.viewport.scrollTop;
    const oldScale = this.scale;
    this.scale = next;
    this.pages.style.setProperty('zoom', String(next));
    this.viewport.scrollTop = oldTop * next / oldScale;
    this.queueStatus();
  }

  private queueStatus() {
    if (!this.ready || this.statusFrame || !this.alive) return;
    this.statusFrame = requestAnimationFrame(() => {
      this.statusFrame = 0;
      if (!this.host.clientHeight) return;
      const viewport = this.viewport.getBoundingClientRect();
      const line = viewport.top + Math.min(80, viewport.height / 4);
      let low = 0;
      let high = this.sections.length;
      while (low < high) {
        const middle = (low + high) >>> 1;
        if (this.sections[middle].getBoundingClientRect().top <= line) low = middle + 1;
        else high = middle;
      }
      const status = { page: this.sections.length ? Math.max(1, low) : 0, pages: this.sections.length, zoom: Math.round(this.scale * 100) };
      const key = `${status.page}/${status.pages}/${status.zoom}`;
      if (key !== this.lastStatus) {
        this.lastStatus = key;
        this.onStatus(status);
      }
    });
  }
}

function textNodes(node: Node): Text[] {
  const walker = window.document.createTreeWalker(node, NodeFilter.SHOW_TEXT);
  const texts: Text[] = [];
  let next: Node | null;
  while ((next = walker.nextNode())) if ((next as Text).data) texts.push(next as Text);
  return texts;
}

function markExcerpts(node: HTMLElement, text: string, excerpts: string[]) {
  const matches: [number, number][] = [];
  for (const excerpt of new Set(excerpts.filter(Boolean))) {
    for (let index = text.indexOf(excerpt); index >= 0; index = text.indexOf(excerpt, index + excerpt.length)) {
      matches.push([index, index + excerpt.length]);
    }
  }
  const merged: [number, number][] = [];
  for (const range of matches.sort((a, b) => a[0] - b[0])) {
    const prior = merged[merged.length - 1];
    if (prior && prior[1] >= range[0]) prior[1] = Math.max(prior[1], range[1]);
    else merged.push(range);
  }
  let offset = 0;
  let first = 0;
  for (const run of textNodes(node)) {
    const original = run.data;
    const end = offset + original.length;
    while (first < merged.length && merged[first][1] <= offset) first++;
    const fragment = window.document.createDocumentFragment();
    let previous = 0;
    for (let i = first; i < merged.length && merged[i][0] < end; i++) {
      const [start, finish] = merged[i];
      const from = Math.max(0, start - offset);
      const to = Math.min(original.length, finish - offset);
      if (from > previous) fragment.append(original.slice(previous, from));
      const mark = window.document.createElement('mark');
      mark.className = 'pp-page-mark';
      mark.textContent = original.slice(from, to);
      fragment.append(mark);
      previous = to;
    }
    if (previous) {
      if (previous < original.length) fragment.append(original.slice(previous));
      run.replaceWith(fragment);
    }
    offset = end;
  }
}
