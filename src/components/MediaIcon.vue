<script setup lang="ts">
defineProps<{ usage: number }>()
</script>

<template>
  <svg width="26" height="26" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
    <g v-if="usage === 0xb5 || usage === 0xb6" :transform="usage === 0xb6 ? 'translate(24 0) scale(-1 1)' : undefined">
      <path d="M4 5.9Q4 4.3 5.5 5.2L16 11.1Q17.5 12 16 12.9L5.5 18.8Q4 19.7 4 18.1Z" />
      <rect x="17" y="5" width="2.8" height="14" rx="1" />
    </g>
    <path v-else-if="usage === 0xcd" d="M2 5.6Q2 4 3.4 4.9L13 11.2Q14.2 12 13 12.8L3.4 19.1Q2 20 2 18.4Z M15 5h2.5v14H15z M20 5h2.5v14H20z" />
    <rect v-else-if="usage === 0xb7" x="5" y="5" width="14" height="14" rx="2" />
    <g v-else-if="usage === 0x70 || usage === 0x6f" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round">
      <circle cx="12" cy="12" :r="usage === 0x70 ? 3.3 : 5" />
      <path v-for="i in 8" :key="i" :transform="'rotate(' + i * 45 + ' 12 12)'" :d="usage === 0x70 ? 'M12 5v1' : 'M12 1.5V4'" />
    </g>
    <g v-else>
      <path d="M2 9a1 1 0 0 1 1-1h3l5-4q1-.7 1 .6v14.8q0 1.3-1 .6l-5-4H3a1 1 0 0 1-1-1z" />
      <g fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round">
        <path v-if="usage === 0xe2" d="M15.5 9l6 6m0-6-6 6" />
        <path v-else d="M15.5 8.5a5 5 0 0 1 0 7" />
        <path v-if="usage === 0xe9" d="M18.5 5.5a9.2 9.2 0 0 1 0 13" />
      </g>
    </g>
  </svg>
</template>
