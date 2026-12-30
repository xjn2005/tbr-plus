<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import ReadingSettings from './ReadingSettings.vue'
import { BookOpen, Bookmark, Inbox, Check, Database, Download, FolderOpen, Highlighter, Library, List, Maximize2, Minimize2, Moon, PanelLeft, Pencil, Search, Star, Sun, Trash2, X } from '@lucide/vue'
import { useReader, type Note } from './store'
import type { Span } from './positions'
import Bookshelf from './Bookshelf.vue'
import ReadingPane from './ReadingPane.vue'

const reader = useReader()
const pane = ref<InstanceType<typeof ReadingPane>>()
const tabs = [
  { name: '书库', icon: Library }, { name: '搜索', icon: Search },
  { name: '目录', icon: List }, { name: '批注', icon: Bookmark },
]
const tab = ref('目录')
const sidebar = ref(false)
const searchBox = ref<HTMLInputElement>()
const noteFilter = ref('全部')
const noteQuery = ref('')
const filtered = computed(() => reader.notes.filter(n =>
  (noteFilter.value === '全部' || (noteFilter.value === '收藏' ? n.starred : n.pending)) &&
  [n.quote, n.note, ...n.tags].some(text => text?.toLowerCase().includes(noteQuery.value.trim().toLowerCase()))
))
const query = ref('')
const searched = ref(false)
const currentOnly = ref(false)
const focusMode = ref(false)
function scope(current: boolean) {
  currentOnly.value = current
  searched.value = false
}
function toggleFocus() {
  sidebar.value = false
  focusMode.value = !focusMode.value
  void nextTick(() => pane.value?.focus())
}
const selection = ref<Span>()
const editing = ref<Note>()
const note = ref('')
const tags = ref('')
const color = ref('yellow')
const colors: Record<string, string> = { yellow: '杏黄', green: '竹青', blue: '天蓝', red: '桃红' }
const confirmDelete = ref<number>()

function panel(name: string) {
  focusMode.value = false
  sidebar.value = true
  tab.value = name
  if (name === '搜索') void nextTick(() => searchBox.value?.focus())
}
function begin(span?: Span, item?: Note) {
  selection.value = span
  editing.value = item
  tags.value = item?.tags.join(' ') ?? ''
  note.value = item?.note ?? ''
  color.value = item?.color ?? 'yellow'
}
async function save() {
  const fields = { note: note.value.trim() || null, tags: tags.value.split(/[，,\s]+/).filter(Boolean) }
  await reader.change(editing.value
    ? { action: 'edit', id: editing.value.id, ...fields }
    : { action: 'add', selection: selection.value, color: color.value, ...fields })
  if (!reader.message) {
    begin()
    window.getSelection()?.removeAllRanges()
    noteFilter.value = '全部'
    noteQuery.value = ''
    panel('批注')
  }
}
function keys(e: KeyboardEvent) {
  if (e.key === 'Escape') {
    if (!selection.value && !editing.value && !confirmDelete.value) {
      sidebar.value = false
      focusMode.value = false
    }
    begin()
    confirmDelete.value = undefined
    return
  }
  if ((e.ctrlKey || e.metaKey) && (e.key === 'k' || e.key === 'f')) {
    e.preventDefault()
    scope(!!reader.chapter && e.key === 'f')
    panel('搜索')
    return
  }
  if (e.key === 'F8' && reader.chapter) { e.preventDefault(); toggleFocus(); return }
  if ((e.ctrlKey || e.metaKey) && e.key === 'o') { e.preventDefault(); void reader.open('file'); return }
  if ((e.target as Element)?.closest('input,textarea,button,[role=dialog]')) return
  const dir = ['PageDown', 'ArrowRight', ' '].includes(e.key) ? 1 : ['PageUp', 'ArrowLeft'].includes(e.key) ? -1 : 0
  if (dir && pane.value) { e.preventDefault(); pane.value.turn(dir) }
}
watch(() => reader.revision, () => {
  noteFilter.value = '全部'
  noteQuery.value = ''
  confirmDelete.value = undefined
  scope(true)
  focusMode.value = false
  tab.value = '目录'
  sidebar.value = false
})
watch(() => reader.chapter, () => {
  begin()
  if (!reader.chapter) scope(false)
  if (!reader.chapter || window.innerWidth < 850) sidebar.value = false
})
onMounted(() => { void reader.init().catch(e => { reader.message = String(e) }); window.addEventListener('keydown', keys) })
onUnmounted(() => window.removeEventListener('keydown', keys))
</script>

<template>
  <div class="shell" :class="[reader.theme, { immersive: focusMode }]" :aria-busy="reader.busy">
    <aside v-if="sidebar">
      <div class="brand flex items-center gap-3"><BookOpen />tbr<span>++</span>
        <button class="ml-auto" title="收起侧栏" @click="sidebar = false"><X /></button>
      </div>
      <nav>
        <button v-for="(t, i) in tabs" :key="t.name" :disabled="i > 1 && !reader.chapter"
          :class="{ active: tab === t.name }" @click="panel(t.name)">
          <component :is="t.icon" />{{ t.name }}
        </button>
      </nav>
      <div class="side-body">
        <template v-if="tab === '书库'">
          <button v-if="reader.chapter" class="action" @click="reader.library"><Library />返回书库首页</button>
          <h2>最近阅读</h2>
          <p v-if="!reader.history.length" class="hint">打开的书会出现在这里。</p>
          <button v-for="entry in reader.history.slice(0, 20)" :key="entry.key" class="entry" @click="reader.open('recent', entry.key)">
            <BookOpen /><span class="truncate">{{ entry.title }}</span>
          </button>
        </template>
        <template v-if="tab === '搜索'">
          <div class="flex gap-1 mb-3" v-if="reader.chapter">
            <button :class="{ active: currentOnly }" @click="scope(true)">本书</button>
            <button :class="{ active: !currentOnly }" @click="scope(false)">全部书籍</button>
          </div>
          <form @submit.prevent="reader.search(query, currentOnly); searched = true">
            <label class="search"><Search /><input ref="searchBox" v-model.trim="query" @input="searched = false" placeholder="正文、批注或标签" required></label>
          </form>
          <button v-if="reader.chapter" class="action" @click="reader.indexBook"><Database />重建本书索引</button>
          <p class="hint" role="status">{{ reader.indexStatus }}</p>
          <p v-if="!searched" class="hint">按回车搜索{{ currentOnly ? "本书" : "书库" }}。</p>
          <p v-else-if="!reader.results.length && !reader.busy" class="hint">没有匹配的内容。</p>
          <button v-for="hit in searched ? reader.results : []" :key="hit.key" class="hit" @click="reader.open('search', hit.key)">
            <b>{{ hit.title }}</b><span>第 {{ hit.chapter + 1 }} 章</span><p>{{ hit.text }}</p>
          </button>
        </template>
        <template v-if="tab === '目录' && reader.chapter">
          <h2>章节</h2>
          <button v-for="item in reader.contents" :key="item.index" class="entry"
            :style="{ paddingLeft: 10 + Math.min(6, item.level) * 14 + 'px' }"
            :class="{ active: item.index === reader.chapter.toc_index }"
            @click="reader.goContents(item.index)">{{ item.title }}</button>
          <template v-if="!reader.contents.length">
            <button v-for="i in reader.chapter.count" :key="i" class="entry"
              :class="{ active: i - 1 === reader.chapter.location.chapter }"
              @click="reader.go({ chapter: i - 1, line: 0, offset: 0 })">第 {{ i }} 章</button>
          </template>
        </template>
        <template v-if="tab === '批注'">
          <div class="flex items-center justify-between">
            <h2>本书摘录 · {{ reader.notes.length }}</h2>
            <button title="导出 Markdown" :disabled="!reader.notes.length" @click="reader.exportNotes"><Download /></button>
          </div>
          <p v-if="!reader.notes.length" class="hint">在正文中选中文字，添加高亮或批注。</p>
          <template v-if="reader.notes.length">
            <label class="search"><Search /><input v-model="noteQuery" placeholder="筛选摘录、笔记和标签"></label>
            <div class="flex gap-1 mt-2 text-sm">
              <button v-for="filter in ['全部','收藏','待整理']" :key="filter" :class="{ active: noteFilter === filter }"
                @click="noteFilter = filter">{{ filter }}</button>
            </div>
            <p class="hint" v-if="!filtered.length">没有符合条件的批注。</p>
          </template>
          <div v-for="n in filtered" :key="n.id" class="card">
            <button class="quote" @click="reader.go({ chapter: n.chapter, line: n.selection.line, offset: n.selection.start })">
              <span :class="n.color"></span>{{ n.quote }}
            </button>
            <p v-if="n.note">{{ n.note }}</p>
            <small>{{ n.tags.map(t => '#' + t).join(' ') }}</small>
            <div class="flex items-center gap-1">
              <small class="grow">第 {{ n.chapter + 1 }} 章</small>
              <button title="待整理" :aria-pressed="n.pending" :class="{ active: n.pending }" @click="reader.change({ action: 'pending', id: n.id })"><Inbox /></button>
              <button title="收藏" @click="reader.change({ action: 'star', id: n.id })"><Star :fill="n.starred ? 'currentColor' : 'none'" /></button>
              <button title="编辑" @click="begin(undefined, n)"><Pencil /></button>
              <button v-if="confirmDelete === n.id" class="danger" @click="reader.change({ action: 'delete', id: n.id }); confirmDelete = undefined">确认删除</button>
              <button v-else title="删除" @click="confirmDelete = n.id"><Trash2 /></button>
            </div>
          </div>
        </template>
      </div>
      <button class="open-file" :disabled="reader.busy" @click="reader.open('file')"><FolderOpen />打开书籍<kbd>Ctrl O</kbd></button>
    </aside>
    <main>
      <Bookshelf v-if="!reader.chapter" @search="panel('搜索')" />
      <button v-else-if="focusMode" class="leave-focus" title="退出专注阅读 (Esc)" @click="toggleFocus"><Minimize2 /></button>
      <header v-else class="flex items-center gap-2">
        <button title="返回书库" @click="reader.library"><Library /></button>
        <button title="侧栏" @click="sidebar = !sidebar"><PanelLeft /></button>
        <div class="grow truncate">
          {{ reader.chapter?.title ?? '我的书库' }}
          <span v-if="reader.chapter?.heading && reader.chapter.heading !== reader.chapter.title"> · {{ reader.chapter.heading }}</span>
        </div>
        <button title="专注阅读 (F8)" @click="toggleFocus"><Maximize2 /></button>
        <button title="本书搜索 (Ctrl F)" @click="scope(true); panel('搜索')"><Search /></button>
        <button title="本书批注" @click="panel('批注')"><Bookmark /></button>
        <button v-if="!sidebar" title="打开书籍" @click="reader.open('file')"><FolderOpen /></button>
        <ReadingSettings />
        <small v-if="reader.indexStatus && reader.indexStatus !== '书库已索引'" class="truncate">{{ reader.indexStatus }}</small>
        <button title="切换主题" @click="reader.toggleTheme">
          <Sun v-if="reader.theme === 'dark'" /><Moon v-else />
        </button>
      </header>
      <ReadingPane v-if="reader.chapter" ref="pane" @select="begin" />
      <form v-if="selection || editing" class="editor" @submit.prevent="save">
        <div class="flex items-center gap-2">
          <Highlighter /><b class="grow">{{ editing ? '编辑批注' : '高亮与批注' }}</b>
          <template v-if="selection">
            <button v-for="(label, key) in colors" :key="key" type="button" :title="label"
              class="swatch" :class="key" @click="color = key"><Check v-if="color === key" /></button>
          </template>
          <button type="button" title="取消" @click="begin()"><X /></button>
        </div>
        <textarea v-model="note" rows="2" placeholder="写下想法（可选）"></textarea>
        <div class="flex gap-2"><input v-model="tags" class="grow" placeholder="标签，用空格分隔">
          <button class="primary" :disabled="reader.busy">保存</button></div>
      </form>
      <div v-if="reader.message || reader.busy" role="status" class="status">
        {{ reader.busy ? '正在处理…' : reader.message }}
        <button v-if="!reader.busy" title="关闭" @click="reader.message = ''"><X /></button>
      </div>
    </main>
  </div>
</template>
