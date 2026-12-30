<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef, watch } from 'vue'
import { ChevronLeft, ChevronRight } from '@lucide/vue'
import { useReader, type Location } from './store'
import { selectionIn, parts, type Span, type Block } from './positions'
import { ChapterAssets, firstVisible, geometry, release, restorePosition, type Slice } from './windows'

const emit = defineEmits<{ select: [span: Span] }>()
const reader = useReader()
const view = ref<HTMLElement>()
const slices = shallowRef<Slice[]>([])
const percent = ref(0)
const pageNumber = ref(1)
const pages = ref(1)
const number = computed(() => reader.chapter?.location.chapter ?? 0)
const content = computed(() => {
  const marks = reader.notes.filter(n => n.chapter === number.value)
  return slices.value.map(slice => ({
    ...slice, rows: slice.rows.map(row => ({ ...row, tag: element(row), parts: parts(row, marks) })),
  }))
})
function element(row: Block) {
  return row.styles.find(s => /^(h[1-6]|blockquote)$/.test(s.kind))?.kind ?? 'p'
}

let assets: ChapterAssets | undefined
let timer = 0
let position: Location | undefined
let loading = false
let restoring = false
let wheelUntil = 0
let generation = 0

function select() {
  const selection = window.getSelection()
  if (!view.value || !selection?.rangeCount) return
  const span = selectionIn(view.value, selection.getRangeAt(0))
  if (span) emit('select', span)
}

function axis() { return geometry(view.value!, reader.vertical, reader.paged) }

function updateProgress() {
  if (!view.value || !reader.chapter || !slices.value.length) return
  const { size, max, distance, start, end } = axis()
  pages.value = Math.max(1, Math.round(max / size) + 1)
  pageNumber.value = Math.round(distance / size) + 1
  let finished = 0
  if (reader.paged) {
    finished = slices.value[0].index + pageNumber.value / pages.value
  } else {
    for (const block of view.value.querySelectorAll<HTMLElement>('[data-window]')) {
      const r = block.getBoundingClientRect()
      if (start(r) >= size) break
      finished = Number(block.dataset.window) + Math.min(1, (size - start(r)) / Math.max(1, end(r) - start(r)))
    }
  }
  percent.value = Math.min(100, Math.round(100 * finished / reader.chapter.windows))
}

function capture(vertical = reader.vertical, paged = reader.paged) {
  clearTimeout(timer)
  if (view.value && !restoring && slices.value.length)
    position = firstVisible(view.value, geometry(view.value, vertical, paged), number.value) ?? position
  return position
}

function save() {
  const at = capture()
  if (at) void reader.remember(at).catch(() => { /* the store displays save errors */ })
}

function scrolled() {
  updateProgress()
  if (restoring || !view.value || !slices.value.length) return
  clearTimeout(timer)
  timer = window.setTimeout(save, 160)
  if (!reader.paged && !loading) {
    const { distance, max, size } = axis()
    if (distance < size && slices.value[0].index > 0) void extend(-1)
    else if (max - distance < size) void extend(1)
  }
}

function reset() {
  generation++
  clearTimeout(timer)
  assets?.dispose()
  slices.value.forEach(release)
  slices.value = []
  loading = false
}

// Pin a retained window in CSS pixels so an append, prepend or eviction
// doesn't snap a partially visible line to the top of the viewport.
async function extend(direction: number) {
  const old = slices.value
  if (!assets || !old.length || loading || !reader.chapter) return
  const index = direction < 0 ? old[0].index - 1 : old[old.length - 1].index + 1
  if (index < 0 || index >= reader.chapter.windows) return
  const token = generation
  loading = true
  try {
    const slice = await assets.load(index)
    if (token !== generation || !view.value) { release(slice); return }
    const before = axis()
    const pin = (direction < 0 ? view.value.firstElementChild : view.value.lastElementChild)!
    const start = before.start(pin.getBoundingClientRect())
    const next = direction < 0 ? [slice, ...old] : [...old, slice]
    if (next.length > 3) {
      // The reader may have reversed direction while the IPC call was pending.
      const evicted = (direction < 0 ? view.value.lastElementChild : view.value.firstElementChild)!
      const rect = evicted.getBoundingClientRect()
      if (before.start(rect) < before.size && before.end(rect) > 0) { release(slice); return }
      release(direction < 0 ? next.pop()! : next.shift()!)
    }
    restoring = true
    slices.value = next
    await nextTick()
    if (token !== generation || !view.value) return
    const after = axis()
    after.move(after.distance + after.start(pin.getBoundingClientRect()) - start)
    updateProgress()
  } catch (e) {
    if (token === generation) reader.message = String(e)
  } finally {
    if (token === generation) { loading = false; restoring = false }
  }
}

async function show(index: number, target?: Location, last = false) {
  const chapter = reader.chapter
  if (!chapter) return
  // A close while fetching the next window must keep the last visible page,
  // not fall back to where the chapter was originally opened.
  position = target ?? capture() ?? chapter.location
  reset()
  const token = generation
  restoring = true
  loading = true
  assets = new ChapterAssets(reader.revision, number.value)
  try {
    const slice = await assets.load(index)
    if (token !== generation) { release(slice); return }
    slices.value = [slice]
    await nextTick()
    const el = view.value
    if (!el || token !== generation) return
    el.scrollTo(0, 0)
    if (last) axis().move(axis().max)
    else if (target) restorePosition(el, axis(), target)
    restoring = false
    loading = false
    updateProgress()
    if (!target) save()
    if (!reader.paged) {
      if (index > 0) await extend(-1)
      if (token === generation && index + 1 < chapter.windows) await extend(1)
    }
  } catch (e) {
    if (token === generation) reader.message = String(e)
  } finally {
    if (token === generation) { loading = false; restoring = false }
  }
}

function reflow() {
  if (!view.value || !position || !slices.value.length) return
  restorePosition(view.value, axis(), position)
  updateProgress()
}

watch(() => reader.chapter, chapter => {
  if (chapter) void show(chapter.window, chapter.location)
}, { immediate: true })
watch(() => [reader.vertical, reader.size, reader.paged, reader.sans, reader.indent, reader.leading, reader.width, reader.gap] as const, async (_, [vertical, , paged]) => {
  if (!slices.value.length) return
  const target = capture(vertical, paged)
  if (!target) return
  const current = [...slices.value].reverse().find(s => {
    const first = s.rows[0]
    return first.line < target.line || (first.line === target.line && first.offset <= target.offset)
  })
  await show(current?.index ?? slices.value[0].index, target)
})
const resize = new ResizeObserver(() => { if (!loading && !restoring) reflow() })
onMounted(() => {
  reader.setCapture(capture)
  if (view.value) resize.observe(view.value)
})
onBeforeUnmount(() => { reader.setCapture(); reset(); resize.disconnect() })

async function turn(direction: number) {
  const el = view.value
  const chapter = reader.chapter
  if (!el || !chapter || !slices.value.length || restoring) return
  const { distance, max, size, move } = axis()
  if (direction > 0 ? distance < max - 1 : distance > 1) {
    if (reader.paged) {
      move((Math.round(distance / size) + direction) * size)
      updateProgress()
      save()
    } else move(distance + Math.max(1, size - reader.size * 2.5) * direction)
    return
  }
  const index = direction < 0 ? slices.value[0].index - 1 : slices.value[slices.value.length - 1].index + 1
  if (index >= 0 && index < chapter.windows) {
    await show(index, undefined, direction < 0)
  } else {
    const adjacent = number.value + direction
    if (adjacent >= 0 && adjacent < chapter.count)
      await reader.go({ chapter: adjacent, line: direction < 0 ? Number.MAX_SAFE_INTEGER : 0, offset: direction < 0 ? Number.MAX_SAFE_INTEGER : 0 })
  }
}
function wheel(e: WheelEvent) {
  if (e.ctrlKey || !e.deltaY) return
  if (reader.paged) {
    e.preventDefault()
    if (performance.now() < wheelUntil) return
    wheelUntil = performance.now() + 300
    void turn(Math.sign(e.deltaY))
  } else if (reader.vertical && view.value) {
    e.preventDefault()
    view.value.scrollLeft -= e.deltaY
  }
}
defineExpose({ turn, focus: () => view.value?.focus() })
</script>

<template>
  <section v-if="reader.chapter" class="pane">
    <div class="reading-frame" :style="{ maxWidth: reader.width + 'px', '--paragraph-gap': reader.gap + 'em' }">
      <article ref="view" tabindex="0" :class="{ vertical: reader.vertical, paged: reader.paged, sans: reader.sans, indent: reader.indent }"
        :style="{ fontSize: reader.size + 'px', lineHeight: reader.leading }" @scroll="scrolled" @wheel="wheel"
        @pointerup="select" @keyup.shift="select">
        <div v-for="slice in content" :key="slice.index" :data-window="slice.index">
          <component :is="row.tag" v-for="row in slice.rows" :key="row.line + '-' + row.offset"
            :data-line="row.line" :data-offset="row.offset">
            <span v-for="part in row.parts" :key="part.offset" :data-char="part.offset"
              :class="[part.classes, part.color]"
              :style="{ fontWeight: part.weight, fontSize: part.size ? part.size + 'em' : undefined,
                fontFamily: part.font != null ? 'BookFont' + part.font + ', serif' : undefined }"><template
                v-if="part.image && slice.images.has(row.line + '-' + part.offset)"><span class="image-marker">{{ part.text }}</span><img
                  :src="slice.images.get(row.line + '-' + part.offset)" alt="插图"></template><template
                v-else>{{ part.text }}</template></span>
          </component>
        </div>
      </article>
    </div>
    <footer class="flex items-center gap-4">
      <button title="上一页" @click="turn(-1)"><ChevronLeft /></button>
      <span>第 {{ number + 1 }} / {{ reader.chapter.count }} 章</span>
      <div class="track grow"><div :style="{ width: percent + '%' }"></div></div>
      <span v-if="reader.paged">本段 {{ pageNumber }} / {{ pages }} 页</span>
      <span>本章 {{ percent }}%</span>
      <button title="下一页" @click="turn(1)"><ChevronRight /></button>
    </footer>
  </section>
</template>
