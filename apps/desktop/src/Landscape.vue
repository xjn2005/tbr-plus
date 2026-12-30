<script setup lang="ts">
// Deterministic ridges keep the printed landscape stable between renders.
function ridge(y: number, amplitude: number, phase: number) {
  const edge = Array.from({ length: 481 }, (_, i) => {
    const x = i * 2
    const wave = (n: number) => Math.sin(x / n + phase)
    const relief = wave(65) + wave(32) * .4 + wave(14) * .21 + wave(6) * .11 + wave(1.1) * .043
    return x + ',' + (y + amplitude * relief - Math.max(0, x - 685) * .35).toFixed(1)
  })
  return 'M0,550 L' + edge.join(' ') + ' V550Z'
}
const layers = [ridge(287, 52, 3), ridge(337, 42, 2), ridge(386, 44, 4), ridge(509, 35, 2.5)]
</script>

<template>
  <svg class="landscape" viewBox="0 0 960 550" preserveAspectRatio="xMaxYMax meet" aria-hidden="true">
    <defs>
      <linearGradient id="wash" x2="0" y2="1">
        <stop stop-color="currentColor"/><stop offset="1" stop-color="currentColor" stop-opacity="0"/>
      </linearGradient>
      <filter id="grain"><feTurbulence baseFrequency=".6" numOctaves="3" stitchTiles="stitch"/></filter>
      <g id="pine" fill="currentColor">
        <path d="M0 0L2-89 4 0Zm2-84L-8-62l7-3-14 18 9-2-15 18 13-3-18 17 26-6 24 7-17-20 11 4-13-19 10 5-12-21 6 2Z"/>
      </g>
    </defs>
    <circle cx="598" cy="168" r="61" fill="var(--sun)"/>
    <g fill="none" stroke="currentColor" stroke-linecap="round" stroke-width="2">
      <path d="M442 141q10-2 16 6 2-10 13-14m-57 29q6-1 10 4 3-6 9-7m45-53q6 0 10 4 3-7 11-9"/>
    </g>
    <path v-for="(d,i) in layers.slice(0,3)" :key="i" :d="d" fill="url(#wash)" :opacity=".26 + i*.18"/>
    <g fill="currentColor" transform="translate(546 427)">
      <path d="M-41 0q31 7 78-2l-10 8h-54ZM2-2v-59Q-16-37-23-4Zm4-1 18-4-18-36Z"/>
      <path d="M-70 12h117l-73 2Zm39 7h75l-63 2Z" opacity=".45"/>
    </g>
    <path :d="layers[3]" fill="currentColor" opacity=".83"/>
    <use v-for="i in 20" :key="i" href="#pine"
      :transform="'translate(' + (785 + i*9) + ' ' + (486 - i*5.7) + ') scale(' + (.20 + (i*13%9)/20 + i/37) + ')'"/>
    <path d="M690 550Q806 422 960 350V550Z" fill="currentColor"/>
    <path d="M0 0H960V550H0Z" filter="url(#grain)" opacity=".11"/>
  </svg>
</template>
