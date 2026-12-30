<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { ArrowRight, BookOpen, FolderOpen, LayoutGrid, List, Moon, Search, Star, Sun } from '@lucide/vue'
import { useReader } from './store'
import BookCover from './BookCover.vue'
import Landscape from './Landscape.vue'

defineEmits<{ search: [] }>()
const reader = useReader()
const filter = ref('')
const latest = computed(() => reader.history[0])
const favorites = ref(false)
const sort = ref(localStorage.shelfSort || 'recent')
const list = ref(localStorage.shelfList === 'true')
watch(sort, value => { localStorage.shelfSort = value })
watch(list, value => { localStorage.shelfList = String(value) })
const collator = new Intl.Collator('zh-CN', { numeric: true })
const books = computed(() => {
  const match = filter.value.toLowerCase()
  const visible = reader.history.filter(b => (!favorites.value || b.favorite) && b.title.toLowerCase().includes(match))
  if (sort.value === 'title') visible.sort((a, b) => collator.compare(a.title, b.title))
  if (sort.value === 'format') visible.sort((a, b) => collator.compare(format(a.title), format(b.title)))
  return visible
})
const format = (name: string) => name.split('.').pop()?.toUpperCase() ?? ''
const title = (name: string) => name.replace(/\.(epub|txt|md|markdown|html?|xhtml|u?pdb)$/i, '')
</script>

<template>
  <div class="shelf" :class="{ empty: !latest }">
    <header>
      <div class="brand"><BookOpen />tbr<span>++</span></div>
      <button class="ml-auto" title="书库搜索" @click="$emit('search')"><Search />搜索书库<kbd>Ctrl K</kbd></button>
      <button title="切换主题" @click="reader.toggleTheme">
        <Sun v-if="reader.theme === 'dark'" /><Moon v-else />
      </button>
    </header>
    <div class="shelf-scroll">
      <section class="hero">
        <Landscape />
        <div class="intro">
          <div class="eyebrow">{{ latest ? '继续阅读' : '我的书库' }}</div>
          <h1 :title="latest?.title">{{ latest ? title(latest.title) : '从一本书开始' }}</h1>
          <p v-if="latest">上次读到第 {{ latest.chapter + 1 }} 章 · 第 {{ latest.line + 1 }} 行</p>
          <p v-else>阅读、摘录，随时回到你标记的段落。</p>
          <div class="flex flex-wrap items-center gap-3">
            <button v-if="latest" class="primary" :disabled="reader.busy" @click="reader.open('recent', latest.key)">继续阅读<ArrowRight /></button>
            <button :class="latest ? 'secondary' : 'primary'" :disabled="reader.busy" @click="reader.open('file')">
              <FolderOpen />打开书籍<kbd v-if="!latest">Ctrl O</kbd>
            </button>
          </div>
          <small v-if="!latest">EPUB · TXT · Markdown · HTML · Haodoo</small>
        </div>
      </section>
      <section class="recents" v-if="latest">
        <div class="shelf-tools flex flex-wrap items-center gap-2">
          <h2>书库</h2><small>{{ books.length }} 本</small>
          <button :aria-pressed="favorites" :class="{ active: favorites }" @click="favorites = !favorites">
            <Star :fill="favorites ? 'currentColor' : 'none'" />收藏
          </button>
          <label class="search ml-auto"><Search /><input v-model.trim="filter" placeholder="筛选书名" aria-label="筛选书名"></label>
          <select aria-label="书库排序" v-model="sort">
            <option value="recent">最近阅读</option><option value="title">按书名</option><option value="format">按格式</option>
          </select>
          <button :title="list ? '网格视图' : '列表视图'" @click="list = !list">
            <LayoutGrid v-if="list" /><List v-else />
          </button>
        </div>
        <div class="books" :class="{ rows: list }">
          <div class="shelf-item" v-for="book in books" :key="book.key">
            <button class="open-recent" :disabled="reader.busy" :title="book.title" @click="reader.open('recent', book.key)">
              <BookCover :book-key="book.key" :epub="format(book.title) === 'EPUB'" />
              <span class="min-w-0"><strong class="block truncate">{{ title(book.title) }}</strong>
                <small>{{ format(book.title) }}　·　第 {{ book.chapter + 1 }} 章</small>
              </span>
            </button>
            <button class="favorite" :title="book.favorite ? '取消收藏' : '收藏本书'" :aria-pressed="book.favorite"
              :disabled="reader.busy" @click="reader.favorite(book.key)"><Star :fill="book.favorite ? 'currentColor' : 'none'" /></button>
          </div>
        </div>
        <p class="hint" v-if="!books.length">{{ favorites && !filter ? '点击书名旁的星标，将书加入收藏。' : '没有符合条件的书名。' }}</p>
      </section>
    </div>
  </div>
</template>
