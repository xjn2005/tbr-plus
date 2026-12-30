<script setup lang="ts">
import { onMounted, onUnmounted, ref, useTemplateRef } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { BookOpen } from '@lucide/vue'

const props = defineProps<{ bookKey: number; epub: boolean }>()
const binding = useTemplateRef('binding')
const url = ref('')
let observer: IntersectionObserver | undefined
let request = 0

function unload() {
  request++
  if (url.value) URL.revokeObjectURL(url.value)
  url.value = ''
}

onMounted(() => {
  if (!props.epub) return
  observer = new IntersectionObserver(async entries => {
    if (!entries.at(-1)?.isIntersecting) return unload()
    const current = ++request
    try {
      const data = await invoke<ArrayBuffer>('read_cover', { key: props.bookKey })
      if (current === request && data.byteLength) url.value = URL.createObjectURL(new Blob([data]))
    } catch {
      // A missing or damaged cover should never block opening the book.
    }
  }, { rootMargin: '120px' })
  observer.observe(binding.value!)
})
onUnmounted(() => {
  observer?.disconnect()
  unload()
})
</script>

<template>
  <span ref="binding" class="binding" aria-hidden="true">
    <img v-if="url" :src="url" alt="" decoding="async" @error="unload">
    <BookOpen v-else />
  </span>
</template>
