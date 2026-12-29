type Edit = { old: string; revised: string };

/** Find changed wording for review, including punctuation in clause splits. */
export function revisionEdits(original: string, revised: string): Edit[] {
  if (original === revised) return [];
  const tokens = (text: string) => text.match(/[\p{L}\p{M}\p{N}]+(?:['’][\p{L}\p{M}\p{N}]+)*|\s+|[^\s]/gu) ?? [];
  const a = tokens(original);
  const b = tokens(revised);
  let start = 0;
  while (start < a.length && start < b.length && a[start] === b[start]) start++;
  let endA = a.length, endB = b.length;
  while (endA > start && endB > start && a[endA - 1] === b[endB - 1]) { endA--; endB--; }
  const rows = endA - start + 1, stride = endB - start + 1;
  if (rows * stride > 300_000) return [{ old: a.slice(start, endA).join(''), revised: b.slice(start, endB).join('') }];

  const table = new Uint16Array(rows * stride);
  for (let i = endA - 1; i >= start; i--) {
    for (let j = endB - 1; j >= start; j--) {
      const at = (i - start) * stride + j - start;
      table[at] = a[i] === b[j] ? table[at + stride + 1] + 1 : Math.max(table[at + stride], table[at + 1]);
    }
  }
  const edits: Edit[] = [];
  let i = start, j = start, old = '', next = '';
  const flush = () => {
    if (old || next) edits.push({ old, revised: next });
    old = ''; next = '';
  };
  while (i < endA || j < endB) {
    const at = (i - start) * stride + j - start;
    if (i < endA && j < endB && a[i] === b[j]) {
      flush(); i++; j++;
    } else if (i < endA && (j === endB || table[at + stride] >= table[at + 1])) {
      old += a[i++];
    } else {
      next += b[j++];
    }
  }
  flush();
  return edits;
}
