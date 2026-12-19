<script setup lang="ts">
import { onMounted, onUnmounted, ref, watch } from 'vue'
import { PopoverRoot, PopoverContent, PopoverTrigger } from 'reka-ui'
import { BookOpen, Bookmark, Check, Database, Download, FolderOpen, Highlighter, Library, List, Minus, Moon, PanelLeft, Pencil, Plus, Search, Star, Sun, Trash2, Type, X } from '@lucide/vue'
import { useReader, type Note } from './store'
import type { Span } from './positions'
import ReadingPane from './ReadingPane.vue'

const reader = useReader()
const pane = ref<InstanceType<typeof ReadingPane>>()
const tabs = [
  { name: '书库', icon: Library }, { name: '搜索', icon: Search },
  { name: '目录', icon: List }, { name: '批注', icon: Bookmark },
]
const tab = ref('书库')
const sidebar = ref(true)
const query = ref('')
const searched = ref(false)
const selection = ref<Span>()
const editing = ref<Note>()
const note = ref('')
const tags = ref('')
const color = ref('yellow')
const colors: Record<string, string> = { yellow: '杏黄', green: '竹青', blue: '天蓝', red: '桃红' }
const confirmDelete = ref<number>()

function panel(name: string) {
  sidebar.value = true
  tab.value = name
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
    panel('批注')
  }
}
function keys(e: KeyboardEvent) {
  if (e.key === 'Escape') { begin(); confirmDelete.value = undefined; return }
  if ((e.ctrlKey || e.metaKey) && e.key === 'o') { e.preventDefault(); void reader.open('file'); return }
  if ((e.target as Element)?.closest('input,textarea,button,[role=dialog]')) return
  const dir = ['PageDown', 'ArrowRight', ' '].includes(e.key) ? 1 : ['PageUp', 'ArrowLeft'].includes(e.key) ? -1 : 0
  if (dir && pane.value) { e.preventDefault(); pane.value.turn(dir) }
}
watch(() => reader.chapter, () => {
  begin()
  if (window.innerWidth < 850) sidebar.value = false
})
onMounted(() => { void reader.init().catch(e => { reader.message = String(e) }); window.addEventListener('keydown', keys) })
onUnmounted(() => window.removeEventListener('keydown', keys))
</script>

<template>
  <div class="shell" :class="reader.theme" :aria-busy="reader.busy">
    <aside v-if="sidebar">
      <div class="brand flex items-center gap-3"><BookOpen />tbr<span>++</span></div>
      <nav>
        <button v-for="(t, i) in tabs" :key="t.name" :disabled="i > 1 && !reader.chapter"
          :class="{ active: tab === t.name }" @click="panel(t.name)">
          <component :is="t.icon" />{{ t.name }}
        </button>
      </nav>
      <div class="side-body">
        <template v-if="tab === '书库'">
          <h2>最近阅读</h2>
          <p v-if="!reader.history.length" class="hint">打开的书会出现在这里。</p>
          <button v-for="entry in reader.history" :key="entry.key" class="entry" @click="reader.open('recent', entry.key)">
            <BookOpen /><span class="truncate">{{ entry.title }}</span>
          </button>
        </template>
        <template v-if="tab === '搜索'">
          <form @submit.prevent="reader.search(query); searched = true">
            <label class="search"><Search /><input v-model.trim="query" placeholder="正文、批注或标签" required></label>
          </form>
          <button v-if="reader.chapter" class="action" @click="reader.indexBook"><Database />重建本书索引</button>
          <p class="hint" role="status">{{ reader.indexStatus }}</p>
          <p v-if="!searched" class="hint">按回车搜索书库。打开书籍和修改批注时会自动更新索引。</p>
          <p v-else-if="!reader.results.length && !reader.busy" class="hint">没有匹配的内容。</p>
          <button v-for="hit in reader.results" :key="hit.key" class="hit" @click="reader.open('search', hit.key)">
            <b>{{ hit.title }}</b><span>第 {{ hit.chapter + 1 }} 章</span><p>{{ hit.text }}</p>
          </button>
        </template>
        <template v-if="tab === '目录' && reader.chapter">
          <h2>章节</h2>
          <button v-for="i in reader.chapter.count" :key="i" class="entry"
            :class="{ active: i - 1 === reader.chapter.location.chapter }"
            @click="reader.go({ chapter: i - 1, line: 0, offset: 0 })">第 {{ i }} 章</button>
        </template>
        <template v-if="tab === '批注'">
          <div class="flex items-center justify-between">
            <h2>本书摘录 · {{ reader.notes.length }}</h2>
            <button title="导出 Markdown" :disabled="!reader.notes.length" @click="reader.exportNotes"><Download /></button>
          </div>
          <p v-if="!reader.notes.length" class="hint">在正文中选中文字，添加高亮或批注。</p>
          <div v-for="n in reader.notes" :key="n.id" class="card">
            <button class="quote" @click="reader.go({ chapter: n.chapter, line: n.selection.line, offset: n.selection.start })">
              <span :class="n.color"></span>{{ n.quote }}
            </button>
            <p v-if="n.note">{{ n.note }}</p>
            <small>{{ n.tags.map(t => '#' + t).join(' ') }}</small>
            <div class="flex items-center gap-1">
              <small class="grow">第 {{ n.chapter + 1 }} 章</small>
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
      <header class="flex items-center gap-2">
        <button title="侧栏" @click="sidebar = !sidebar"><PanelLeft /></button>
        <div class="grow truncate">
          {{ reader.chapter?.title ?? '我的书库' }}
          <span v-if="reader.chapter?.heading && reader.chapter.heading !== reader.chapter.title"> · {{ reader.chapter.heading }}</span>
        </div>
        <button v-if="!sidebar" title="打开书籍" @click="reader.open('file')"><FolderOpen /></button>
        <PopoverRoot v-if="reader.chapter">
          <PopoverTrigger title="阅读排版"><Type /></PopoverTrigger>
          <PopoverContent class="popover" align="end" :side-offset="8">
            <div class="flex items-center justify-between">
              <button title="缩小" :disabled="reader.size <= 14" @click="reader.size--"><Minus /></button>
              {{ reader.size }} px
              <button title="放大" :disabled="reader.size >= 38" @click="reader.size++"><Plus /></button>
            </div>
            <div class="flex gap-2">
              <button :class="{ active: !reader.vertical }" @click="reader.vertical = false">横排</button>
              <button :class="{ active: reader.vertical }" @click="reader.vertical = true">竖排</button>
            </div>
            <div class="flex gap-2">
              <button :class="{ active: !reader.paged }" @click="reader.paged = false">滚动</button>
              <button :class="{ active: reader.paged }" @click="reader.paged = true">分页</button>
            </div>
          </PopoverContent>
        </PopoverRoot>
        <small v-if="reader.indexStatus && reader.indexStatus !== '书库已索引'" class="truncate">{{ reader.indexStatus }}</small>
        <button title="切换主题" @click="reader.theme = reader.theme === 'dark' ? 'paper' : 'dark'">
          <Sun v-if="reader.theme === 'dark'" /><Moon v-else />
        </button>
      </header>
      <ReadingPane v-if="reader.chapter" ref="pane" @select="begin" />
      <section v-else class="welcome">
        <svg viewBox="0 0 240 141" width="220" aria-hidden="true">
          <circle cx="151" cy="48" r="35" fill="var(--yellow)" opacity=".7"/>
          <g stroke="currentColor" fill="var(--paper)" stroke-width="1.8" stroke-linejoin="round">
            <path d="M15 57Q62 45 120 79Q178 45 225 57L221 120Q169 109 120 132Q71 109 19 120Z" fill="currentColor"/>
            <path d="M22 50Q70 42 120 73Q170 42 218 50V112Q160 106 120 128Q80 106 22 112Z"/>
            <path d="M30 43Q73 40 120 69Q167 40 210 43V105Q164 101 120 126Q76 101 30 105Z"/>
            <path d="M120 69V126M40 60Q73 61 107 80M40 70Q73 71 107 90M40 80Q73 81 94 93M133 80Q167 61 200 60M133 90Q167 71 200 70M133 100Q148 91 168 86" fill="none" opacity=".48"/>
            <path d="M169 50V94L176 87L183 90V46Z" fill="var(--red)" stroke="none"/>
          </g>
        </svg>
        <h1>{{ reader.history.length ? '继续阅读' : '从一本书开始' }}</h1>
        <p>{{ reader.history[0]?.title ?? '支持 EPUB、TXT、HTML、Markdown 和 Haodoo' }}</p>
        <button class="primary" @click="reader.open(reader.history.length ? 'recent' : 'file', reader.history[0]?.key)" :disabled="reader.busy">
          <BookOpen v-if="reader.history.length" /><FolderOpen v-else />{{ reader.history.length ? '回到上次阅读' : '打开本地图书' }}
        </button>
      </section>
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
