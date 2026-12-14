import { ref, watch, shallowRef } from 'vue'
import { defineStore } from 'pinia'
import { invoke, isTauri } from '@tauri-apps/api/core'
import type { Span } from './positions'

export type Location = { chapter: number; line: number; offset: number }
export type Chapter = { title: string; heading: string | null; count: number; location: Location; lines: string[] }
export type Entry = { key: number; title: string; chapter: number; text: string | null }
export type Note = { id: number; quote: string; selection: Span; chapter: number; note: string | null; tags: string[]; color: string; starred: boolean }
type Page = { revision: number; chapter: Chapter; notes: Note[] }

export const useReader = defineStore('reader', () => {
  const chapter = shallowRef<Chapter>()
  const notes = shallowRef<Note[]>([])
  const history = ref<Entry[]>([])
  const results = ref<Entry[]>([])
  const revision = ref(0)
  const busy = ref(false)
  const message = ref('')
  const theme = ref(localStorage.theme === 'dark' ? 'dark' : 'paper')
  const vertical = ref(localStorage.vertical === 'true')
  const size = ref(Number(localStorage.size) || 21)
  watch([theme, vertical, size], () => {
    localStorage.theme = theme.value
    localStorage.vertical = String(vertical.value)
    localStorage.size = String(size.value)
  })

  async function run(task: () => Promise<void>) {
    if (busy.value) return
    busy.value = true
    message.value = ''
    try {
      if (!isTauri()) throw new Error('请通过 pnpm desktop 启动桌面端以访问本地图书。')
      await task()
    } catch (error) {
      message.value = String(error)
    } finally {
      busy.value = false
    }
  }

  async function refresh() {
    history.value = await invoke<Entry[]>('recent')
  }

  function open(source: 'initial' | 'file' | 'recent' | 'search', index = 0) {
    return run(async () => {
      const page = await invoke<Page | null>('open_book', { source, index })
      if (!page) return
      revision.value = page.revision
      notes.value = page.notes
      chapter.value = page.chapter
      await refresh()
    })
  }

  function go(location: Location) {
    return run(async () => {
      chapter.value = await invoke<Chapter>('navigate', { revision: revision.value, location, saveOnly: false })
    })
  }

  async function remember(location: Location) {
    if (busy.value || !chapter.value) return
    try {
      await invoke('navigate', { revision: revision.value, location, saveOnly: true })
    } catch (error) { message.value = String(error) }
  }

  function change(change: Record<string, unknown>) {
    return run(async () => {
      notes.value = await invoke<Note[]>('change_note', { revision: revision.value, chapter: chapter.value?.location.chapter, change })
    })
  }

  function search(query: string) {
    return run(async () => { results.value = await invoke<Entry[]>('search', { query }) })
  }

  function indexBook() {
    return run(async () => {
      const count = await invoke<number>('index_book', { revision: revision.value })
      message.value = '已更新书库索引，共 ' + count + ' 个片段'
    })
  }

  function exportNotes() {
    return run(async () => {
      if (await invoke<boolean>('export_notes', { revision: revision.value })) message.value = '摘录已导出'
    })
  }

  return { chapter, notes, history, results, revision, busy, message, theme, vertical, size,
    open, go, remember, change, search, indexBook, exportNotes, init: async () => { await run(refresh); if (!message.value) await open('initial') } }
})
