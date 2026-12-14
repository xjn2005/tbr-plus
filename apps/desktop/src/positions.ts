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
    return { line: Number(row.dataset.line), offset: charOffset(row.textContent ?? '', before.toString().length) }
  }
  const start = point(range.startContainer, range.startOffset)
  const end = point(range.endContainer, range.endOffset)
  return start && end && !range.collapsed && range.toString().trim()
    ? { line: start.line, start: start.offset, end_line: end.line, end: end.offset }
    : null
}

export function segments(text: string, line: number, marks: Mark[]): Segment[] {
  const active = marks.filter(m => m.selection.line <= line && m.selection.end_line >= line)
  if (!active.length) return [{ text }]
  const chars = Array.from(text)
  const colors = new Array<string | undefined>(chars.length)
  for (const { selection: s, color } of active) {
    colors.fill(color, s.line === line ? s.start : 0, s.end_line === line ? s.end : chars.length)
  }
  const result: Segment[] = []
  for (let i = 0; i < chars.length;) {
    const start = i++
    while (i < chars.length && colors[i] === colors[start]) i++
    result.push({ text: chars.slice(start, i).join(''), color: colors[start] })
  }
  return result
}
