import { reactive, ref, watch, shallowRef, toRefs } from 'vue'
import { defineStore } from 'pinia'
import { invoke, isTauri } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'
import type { Span } from './positions'

export type Location = { chapter: number; line: number; offset: number }
export type ContentsEntry = { index: number; title: string; level: number }
export type Chapter = { toc_index: number | null; title: string; heading: string | null; count: number; location: Location; window: number; windows: number }
type Entry = { key: number; title: string; chapter: number }
type ShelfBook = Entry & { line: number; favorite: boolean }
export type Note = { id: number; quote: string; selection: Span; chapter: number; note: string | null; tags: string[]; color: string; starred: boolean; pending: boolean }
type Page = { revision: number; chapter: Chapter; contents: ContentsEntry[]; notes: Note[] }

export const useReader = defineStore('reader', () => {
  const chapter = shallowRef<Chapter>()
  const contents = shallowRef<ContentsEntry[]>([])
  const notes = shallowRef<Note[]>([])
  const history = ref<ShelfBook[]>([])
  const results = shallowRef<(Entry & { text: string })[]>([])
  const revision = ref(0)
  const busy = ref(false)
  const indexStatus = ref('')
  const message = ref('')
  const theme = ref(localStorage.theme === 'dark' ? 'dark' : localStorage.theme === 'warm' ? 'warm' : 'paper')
  const defaults = { size: 21, leading: 1.9, width: 780, gap: 0.75, sans: false, indent: false, vertical: false, paged: false }
  const number = (key: keyof typeof defaults, min: number, max: number) =>
    Math.max(min, Math.min(max, Number(localStorage[key]) || Number(defaults[key])))
  const layout = reactive({
    size: number('size', 14, 38), leading: number('leading', 1.5, 2.5),
    width: number('width', 480, 1080), gap: number('gap', .25, 1.75),
    sans: localStorage.sans === 'true', indent: localStorage.indent === 'true',
    vertical: localStorage.vertical === 'true', paged: localStorage.paged === 'true',
  })
  function resetLayout() { Object.assign(layout, defaults) }
  function toggleTheme() { theme.value = theme.value === 'dark' ? 'paper' : 'dark' }
  watch(theme, value => { localStorage.theme = value })
  watch(layout, values => {
    for (const [key, value] of Object.entries(values)) localStorage.setItem(key, String(value))
  })

  let closing = false
  async function run(task: () => Promise<void>) {
    if (busy.value || closing) return
    busy.value = true
    message.value = ''
    try {
      if (!isTauri()) throw new Error('请在 tbr++ 桌面应用中访问本地图书。')
      await task()
    } catch (error) {
      message.value = String(error)
    } finally {
      busy.value = false
    }
  }

  async function refresh() {
    history.value = await invoke<ShelfBook[]>('recent')
  }

  // While the native session switches, the DOM still describes the old book.
  // Fence its scroll callbacks and wait for the new location before closing.
  let navigation: Promise<void> | undefined
  function switchPage(task: () => Promise<void>) {
    return run(async () => {
      navigation = task()
      try { await navigation }
      finally { navigation = undefined }
    })
  }

  function open(source: 'initial' | 'file' | 'recent' | 'search', index = 0) {
    return switchPage(async () => {
      await flush()
      const page = await invoke<Page | null>('open_book', { source, index })
      if (!page) return
      revision.value = page.revision
      indexStatus.value = progress.get(page.revision) ?? '等待索引'
      progress.clear()
      contents.value = page.contents ?? []
      notes.value = page.notes
      chapter.value = page.chapter
      await refresh()
    })
  }

  function library() {
    return switchPage(async () => {
      await flush()
      await refresh()
      chapter.value = undefined
      contents.value = []
      notes.value = []
    })
  }

  function goContents(index: number) {
    return switchPage(async () => {
      await pending
      chapter.value = await invoke<Chapter>('go_contents', { revision: revision.value, index })
    })
  }

  function go(location: Location) {
    return switchPage(async () => {
      await pending
      chapter.value = await invoke<Chapter>('navigate', { revision: revision.value, location, saveOnly: false })
    })
  }

  // Serialize writes and skip superseded pages when IPC is slower than paging.
  let pending = Promise.resolve()
  let latest = 0
  let capture: (() => Location | undefined) | undefined
  function setCapture(callback?: () => Location | undefined) { capture = callback }
  function remember(location: Location) {
    if (navigation || closing) return pending
    return write(location)
  }
  function write(location: Location) {
    const sequence = ++latest
    const args = { revision: revision.value, location, saveOnly: true }
    const saved = pending.then(() => {
      if (sequence === latest) return invoke<void>('navigate', args)
    })
    pending = saved.catch(error => { message.value = String(error) })
    return saved
  }
  async function flush() {
    const position = capture?.()
    if (position) await write(position)
    else await pending
  }

  const progress = new Map<number, string>()
  async function init() {
    if (!isTauri()) return
    await getCurrentWindow().onCloseRequested(async event => {
      if (closing) { event.preventDefault(); return }
      closing = true
      try {
        await navigation?.catch(() => { /* run reports the failed navigation */ })
        await flush()
      }
      catch (error) {
        event.preventDefault()
        closing = false
        message.value = '进度保存失败，请重试。' + String(error)
      }
    })
    await listen<[number, number, string | null]>('library-progress', ({ payload: [id, percent, error] }) => {
      const status = error ? '索引失败 · ' + error : percent === 100 ? '书库已索引' : '索引中 ' + percent + '%'
      if (id === revision.value) indexStatus.value = status
      else if (id > revision.value) progress.set(id, status)
    })
    await run(refresh)
    if (!message.value) await open('initial')
  }

  function change(change: Record<string, unknown>) {
    return run(async () => {
      notes.value = await invoke<Note[]>('change_note', { revision: revision.value, chapter: chapter.value?.location.chapter, change })
    })
  }

  function favorite(key: number) {
    return run(async () => {
      const book = history.value.find(item => item.key === key)
      if (!book) return
      const favorite = !book.favorite
      await invoke('set_favorite', { key, favorite })
      book.favorite = favorite
    })
  }

  function search(query: string, current: boolean) {
    return run(async () => { results.value = await invoke<typeof results.value>('search', { query, revision: current ? revision.value : null }) })
  }

  function indexBook() {
    return run(async () => {
      await invoke('index_book', { revision: revision.value })
    })
  }

  function exportNotes() {
    return run(async () => {
      if (await invoke<boolean>('export_notes', { revision: revision.value })) message.value = '摘录已导出'
    })
  }

  return { chapter, notes, history, results, revision, busy, message, theme, toggleTheme, ...toRefs(layout), resetLayout,
    contents, library, favorite, goContents, open, go, remember, setCapture, change, search, indexBook, exportNotes, init, indexStatus }
})
