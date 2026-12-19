export type Span = { line: number; start: number; end_line: number; end: number }
export type Mark = { selection: Span; color: string }
export type Segment = { text: string; color?: string }

// DOM Range offsets in text nodes are UTF-16 code units. Rust counts Unicode scalars.
export function charOffset(text: string, units: number) {
  return Array.from(text.slice(0, units)).length
}

export function selectionIn(root: HTMLElement, range: Range): Span | null {
  const point = (node: Node, offset: number) => {
    const element = node instanceof Element ? node : node.parentElement
    const row = element?.closest<HTMLElement>('[data-line]')
    if (!row || !root.contains(row)) return null
    const before = document.createRange()
    before.selectNodeContents(row)
    before.setEnd(node, offset)
    return { line: Number(row.dataset.line), offset: Number(row.dataset.offset ?? 0) + charOffset(row.textContent ?? '', before.toString().length) }
  }
  const start = point(range.startContainer, range.startOffset)
  const end = point(range.endContainer, range.endOffset)
  return start && end && !range.collapsed && range.toString().trim()
    ? { line: start.line, start: start.offset, end_line: end.line, end: end.offset }
    : null
}

export type Run = { start: number; end: number; kind: string; value: number }
export type Block = { text: string; line: number; offset: number; styles: Run[] }
export type Part = Segment & { offset: number; classes: string[]; image: boolean; font?: number; size?: number; weight?: number }

export function parts(row: Block, marks: Mark[]): Part[] {
  const { line, text, offset, styles } = row
  const chars = Array.from(text)
  const bounds = new Set([0, chars.length])
  const active: { start: number; end: number; color: string }[] = []
  for (const s of styles) { bounds.add(s.start); bounds.add(s.end) }
  for (const { selection: s, color } of marks) {
    if (s.line > line || s.end_line < line) continue
    const start = s.line === line ? Math.max(0, s.start - offset) : 0
    const end = s.end_line === line ? Math.min(chars.length, s.end - offset) : chars.length
    if (start >= end) continue
    active.push({ start, end, color })
    bounds.add(start)
    bounds.add(end)
  }
  const sorted = [...bounds].sort((a, b) => a - b)
  return sorted.slice(0, -1).map((start, i) => {
    const part: Part = { text: chars.slice(start, sorted[i + 1]).join(''), offset: offset + start, classes: [], image: false }
    for (const run of styles) {
      if (run.start > start || run.end <= start) continue
      switch (run.kind) {
        case 'image': part.image = true; break
        case 'font': part.font = run.value; break
        case 'size': part.size = run.value; break
        case 'weight': part.weight = run.value; break
        default: part.classes.push('book-' + run.kind)
      }
    }
    for (const mark of active) if (mark.start <= start && start < mark.end) part.color = mark.color
    return part
  })
}

export function segments(text: string, line: number, marks: Mark[]): Segment[] {
  return parts({ text, line, offset: 0, styles: [] }, marks).map(({ text, color }) => color ? { text, color } : { text })
}
