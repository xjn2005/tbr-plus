<script setup lang="ts">
import { PopoverRoot, PopoverContent, PopoverTrigger } from 'reka-ui'
import { Minus, Plus, Type } from '@lucide/vue'
import { useReader } from './store'

const reader = useReader()
const themes = { paper: '素白', warm: '暖纸', dark: '夜间' } as const
</script>

<template>
  <PopoverRoot>
    <PopoverTrigger title="阅读排版"><Type /></PopoverTrigger>
    <PopoverContent class="popover" align="end" :side-offset="8">
      <div class="flex items-center justify-between"><strong>阅读排版</strong>
        <button class="reset" @click="reader.resetLayout">重置排版</button>
      </div>
      <div class="flex gap-2">
        <button v-for="(label, value) in themes" :key="value" :aria-pressed="reader.theme === value"
          :class="['tone', value, { active: reader.theme === value }]" @click="reader.theme = value">{{ label }}</button>
      </div>
      <div class="flex items-center justify-between">
        <button title="缩小" :disabled="reader.size <= 14" @click="reader.size--"><Minus /></button>
        {{ reader.size }} px
        <button title="放大" :disabled="reader.size >= 38" @click="reader.size++"><Plus /></button>
      </div>
      <label class="flex gap-2 items-center">行距 <input aria-label="行距" type="range" min="1.5" max="2.5" step="0.1" v-model.number="reader.leading">{{ reader.leading.toFixed(1) }}</label>
      <div class="flex gap-2">
        <button :class="{ active: !reader.sans }" @click="reader.sans = false">宋体</button>
        <button :class="{ active: reader.sans }" @click="reader.sans = true">黑体</button>
      </div>
      <label class="flex gap-2 items-center">段距 <input aria-label="段距" type="range" min="0.25" max="1.75" step="0.25" v-model.number="reader.gap">{{ reader.gap.toFixed(2) }}</label>
      <label class="flex gap-2 items-center">版心 <input aria-label="版心宽度" type="range" min="480" max="1080" step="20" v-model.number="reader.width">{{ reader.width }} px</label>
      <label class="flex gap-2 items-center"><input type="checkbox" v-model="reader.indent">首行缩进</label>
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
</template>
