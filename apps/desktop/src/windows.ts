import { invoke } from '@tauri-apps/api/core'
import type { Block } from './positions'
import type { Location } from './store'

export type Slice = { index: number; rows: Block[]; images: Map<string, string> }

export function release(slice: Slice) {
  for (const url of slice.images.values()) URL.revokeObjectURL(url)
}

// Resource IDs refer to parsed chapter content. No book-supplied URLs or CSS
// are passed to the WebView.
export class ChapterAssets {
  private fonts = new Map<number, Promise<void>>()
  private faces: FontFace[] = []
  disposed = false
  readonly source: { revision: number; chapter: number }

  constructor(revision: number, chapter: number) {
    this.source = { revision, chapter }
  }

  private asset(asset: object) {
    return invoke<ArrayBuffer>('read_asset', { ...this.source, asset })
  }

  private async font(id: number) {
    const bytes = await this.asset({ kind: 'font', id })
    if (!bytes.byteLength || this.disposed) return
    const face = await new FontFace('BookFont' + id, bytes).load()
    if (this.disposed) return
    document.fonts.add(face)
    this.faces.push(face)
  }

  async load(index: number): Promise<Slice> {
    const rows = await invoke<Block[]>('read_window', { ...this.source, index })
    const slice = { rows, index, images: new Map<string, string>() }
    for (const row of rows) {
      for (const run of row.styles) {
        if (this.disposed) { release(slice); return slice }
        if (run.kind === 'font') {
          if (!this.fonts.has(run.value)) this.fonts.set(run.value, this.font(run.value).catch(() => {}))
          await this.fonts.get(run.value)
        } else if (run.kind === 'image') {
          const offset = row.offset + run.start
          const bytes = await this.asset({ kind: 'image', line: row.line, offset }).catch(() => null)
          if (!bytes?.byteLength) continue
          const url = URL.createObjectURL(new Blob([bytes]))
          const img = new Image()
          img.src = url
          try {
            await img.decode()
            slice.images.set(row.line + '-' + offset, url)
          } catch { URL.revokeObjectURL(url) }
        }
      }
    }
    return slice
  }

  dispose() {
    this.disposed = true
    for (const face of this.faces) document.fonts.delete(face)
  }
}

// The page axis is the inline axis of a CSS multicolumn layout. Continuous
// reading advances on the block axis, including right-to-left vertical text.
export function geometry(el: HTMLElement, vertical: boolean, paged: boolean) {
  const horizontal = vertical !== paged
  const reverse = vertical && !paged
  const rect = el.getBoundingClientRect()
  // CSS columns can have fractional widths. Rounding each column to clientWidth
  // accumulates an error of several characters by the end of a long window.
  const size = paged ? (horizontal ? rect.width : rect.height) : (horizontal ? el.clientWidth : el.clientHeight)
  const distance = horizontal ? Math.abs(el.scrollLeft) : el.scrollTop
  const extent = horizontal ? el.scrollWidth : el.scrollHeight
  const max = paged ? Math.max(0, Math.round(extent / size) - 1) * size : extent - size
  const start = (r: DOMRect) => reverse ? rect.right - r.right : horizontal ? r.left - rect.left : r.top - rect.top
  const end = (r: DOMRect) => reverse ? rect.right - r.left : horizontal ? r.right - rect.left : r.bottom - rect.top
  function move(to: number) {
    if (horizontal) el.scrollLeft = reverse ? -to : to
    else el.scrollTop = to
  }
  return { size, distance, max, start, end, move, paged }
}

type Axis = ReturnType<typeof geometry>

// Vue can surround a text fragment with empty text nodes. An image instead
// has a nested marker which occupies one source character for selections.
function runText(part: HTMLElement) {
  return [...part.childNodes].find((node): node is Text => node instanceof Text && node.length > 0)
}

function charRect(node: Text, index: number) {
  const range = document.createRange()
  const text = node.data
  if (index && index < text.length && /[\uDC00-\uDFFF]/.test(text[index])) index--
  range.setStart(node, index)
  range.setEnd(node, Math.min(text.length, index + ((text.codePointAt(index) ?? 0) > 65535 ? 2 : 1)))
  return range.getBoundingClientRect()
}

export function firstVisible(el: HTMLElement, axis: Axis, chapter: number): Location | undefined {
  const visible = (r: DOMRect) => axis.end(r) > 1 && axis.start(r) < axis.size - 1
  const rows = el.querySelectorAll<HTMLElement>('[data-line]')
  for (const row of rows) {
    if (![...row.getClientRects()].some(visible)) continue
    const line = Number(row.dataset.line)
    for (const part of row.querySelectorAll<HTMLElement>('[data-char]')) {
      if (![...part.getClientRects()].some(visible)) continue
      const offset = Number(part.dataset.char)
      const text = runText(part)
      if (!text) return { chapter, line, offset }
      let lo = 0, hi = text.length
      while (lo < hi) {
        const mid = (lo + hi) >> 1
        if (axis.end(charRect(text, mid)) <= 1) lo = mid + 1
        else hi = mid
      }
      if (lo < text.length) return { chapter, line, offset: offset + Array.from(text.data.slice(0, lo)).length }
    }
    return { chapter, line, offset: Number(row.dataset.offset) }
  }
}

export function restorePosition(el: HTMLElement, axis: Axis, position: Location) {
  const rows = el.querySelectorAll<HTMLElement>('[data-line="' + position.line + '"]')
  const row = [...rows].reverse().find(r => Number(r.dataset.offset) <= position.offset)
  if (!row) return
  const part = [...row.querySelectorAll<HTMLElement>('[data-char]')].reverse().find(p => Number(p.dataset.char) <= position.offset)
  let rect = (part ?? row).getBoundingClientRect()
  const text = part && runText(part)
  if (part && text) {
    const index = Array.from(text.data).slice(0, position.offset - Number(part.dataset.char)).join('').length
    rect = charRect(text, index)
  }
  const absolute = axis.distance + axis.start(rect)
  axis.move(axis.paged ? Math.floor((absolute + 0.5) / axis.size) * axis.size : Math.max(0, absolute - 10))
}
