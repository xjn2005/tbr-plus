<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { ChevronLeft, ChevronRight } from '@lucide/vue'
import { useReader, type Location } from './store'
import { selectionIn, segments, type Span } from './positions'

const emit = defineEmits<{ select: [span: Span] }>()
const reader = useReader()
const view = ref<HTMLElement>()
const percent = ref(0)
const number = computed(() => reader.chapter?.location.chapter ?? 0)
const lines = computed(() => {
  const marks = reader.notes.filter(n => n.chapter === number.value)
  return reader.chapter?.lines.map((text, i) => segments(text, i, marks))
})
let timer = 0
let location: Location | undefined
let restoring = false

function select() {
  const selection = window.getSelection()
  if (!view.value || !selection?.rangeCount) return
  const span = selectionIn(view.value, selection.getRangeAt(0))
  if (span) emit('select', span)
}

function updateProgress() {
  const el = view.value!
  const range = reader.vertical ? el.scrollWidth - el.clientWidth : el.scrollHeight - el.clientHeight
  const distance = reader.vertical ? Math.abs(el.scrollLeft) : el.scrollTop
  percent.value = range > 0 ? Math.min(100, Math.round(100 * distance / range)) : 100
}

function visiblePosition(): Location {
  const el = view.value!
  const bounds = el.getBoundingClientRect()
  const before = (r: DOMRect) => reader.vertical ? r.left >= bounds.right : r.bottom <= bounds.top
  const rows = el.children
  let lo = 0, hi = rows.length - 1
  while (lo < hi) {
    const mid = (lo + hi) >> 1
    if (before(rows[mid].getBoundingClientRect())) lo = mid + 1
    else hi = mid
  }
  const row = rows[lo]
  let offset = 0
  for (const span of row.children) {
    const text = span.textContent ?? ''
    if (before(span.getBoundingClientRect())) {
      offset += Array.from(text).length
      continue
    }
    if (!span.firstChild) break
    const chars = Array.from(text)
    const range = document.createRange()
    let start = 0, end = chars.length
    while (start < end) {
      const mid = (start + end) >> 1
      range.setStart(span.firstChild, chars.slice(0, mid).join('').length)
      range.setEnd(span.firstChild, chars.slice(0, mid + 1).join('').length)
      if (before(range.getBoundingClientRect())) start = mid + 1
      else end = mid
    }
    offset += start
    break
  }
  return { chapter: number.value, line: lo, offset }
}

function scrolled() {
  updateProgress()
  if (restoring) return
  clearTimeout(timer)
  timer = window.setTimeout(() => {
    if (!view.value?.children.length) return
    location = visiblePosition()
    void reader.remember(location)
  }, 180)
}

async function restore(target?: Location) {
  clearTimeout(timer)
  restoring = true
  await nextTick()
  const el = view.value
  if (!el || !target) { restoring = false; return }
  const row = el.children[target.line]
  el.scrollTo(0, 0)
  if (row && (target.line || target.offset)) {
    let rect = row.getBoundingClientRect()
    let offset = target.offset
    for (const span of row.children) {
      const chars = Array.from(span.textContent ?? '')
      if (offset >= chars.length) { offset -= chars.length; continue }
      if (span.firstChild) {
        const range = document.createRange()
        range.setStart(span.firstChild, chars.slice(0, offset).join('').length)
        range.setEnd(span.firstChild, chars.slice(0, offset + 1).join('').length)
        rect = range.getBoundingClientRect()
      }
      break
    }
    const box = el.getBoundingClientRect()
    if (reader.vertical) el.scrollLeft = rect.right - box.right + 16
    else el.scrollTop = rect.top - box.top - 16
  }
  updateProgress()
  requestAnimationFrame(() => { restoring = false })
}

watch(() => reader.chapter, chapter => {
  location = chapter?.location
  void restore(location)
}, { immediate: true })
watch(() => [reader.vertical, reader.size], () => restore(location))
const resize = new ResizeObserver(() => {
  if (!restoring && location) void restore(location)
})
onMounted(() => { if (view.value) resize.observe(view.value) })
onBeforeUnmount(() => {
  clearTimeout(timer)
  resize.disconnect()
})

function turn(direction: number) {
  const el = view.value
  if (!el) return
  const v = reader.vertical
  const at = v ? Math.abs(el.scrollLeft) : el.scrollTop
  const size = v ? el.clientWidth : el.clientHeight
  const max = (v ? el.scrollWidth : el.scrollHeight) - size
  if (direction > 0 ? at < max - 1 : at > 1) {
    const delta = Math.max(1, size - reader.size * 2.5) * direction
    el.scrollBy({ left: v ? -delta : 0, top: v ? 0 : delta, behavior: 'smooth' })
  } else {
    const chapter = number.value + direction
    if (chapter >= 0 && chapter < (reader.chapter?.count ?? 0))
      void reader.go({ chapter, line: 0, offset: 0 })
  }
}

function wheel(e: WheelEvent) {
  if (reader.vertical && e.deltaY && !e.ctrlKey) {
    e.preventDefault()
    view.value!.scrollLeft -= e.deltaY
  }
}
defineExpose({ turn })
</script>

<template>
  <section v-if="reader.chapter" class="pane">
    <div class="reading-frame">
      <article ref="view" tabindex="0" :class="{ vertical: reader.vertical }"
        :style="{ fontSize: reader.size + 'px' }" @scroll="scrolled" @wheel="wheel"
        @pointerup="select" @keyup.shift="select"><p v-for="(parts, i) in lines" :key="i"
          :data-line="i"><span v-for="(part, j) in parts" :key="j" :class="part.color">{{ part.text }}</span></p></article>
    </div>
    <footer class="flex items-center gap-4">
      <button title="上一页" @click="turn(-1)"><ChevronLeft /></button>
      <span>第 {{ number + 1 }} / {{ reader.chapter.count }} 章</span>
      <div class="track grow"><div :style="{ width: percent + '%' }"></div></div>
      <span>本章 {{ percent }}%</span>
      <button title="下一页" @click="turn(1)"><ChevronRight /></button>
    </footer>
  </section>
</template>
