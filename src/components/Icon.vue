<script setup lang="ts">
/** Minimal stroke icons drawn in a 24×24 box. */
withDefaults(defineProps<{ name: 'mic' | 'ccw' | 'cw' | 'chevron' | 'close' | 'plus' | 'eye-off' | 'minus-circle' | 'help' | 'folder' | 'arrow-up' | 'arrow-down'; size?: number }>(), { size: 18 })
</script>

<template>
  <svg
    class="icon"
    viewBox="0 0 24 24"
    :width="size"
    :height="size"
    fill="none"
    stroke="currentColor"
    stroke-width="1.8"
    stroke-linecap="round"
    stroke-linejoin="round"
    aria-hidden="true"
  >
    <template v-if="name === 'mic'">
      <rect x="9" y="3" width="6" height="11" rx="3" />
      <path d="M5.5 11.5a6.5 6.5 0 0 0 13 0" />
      <path d="M12 18v3" />
    </template>
    <template v-else-if="name === 'ccw'">
      <path d="M4 5v5h5" />
      <path d="M4.6 13.5A8 8 0 1 0 6 7.3L4 10" />
    </template>
    <template v-else-if="name === 'cw'">
      <path d="M20 5v5h-5" />
      <path d="M19.4 13.5A8 8 0 1 1 18 7.3L20 10" />
    </template>
    <template v-else-if="name === 'chevron'">
      <path d="M9 6l6 6-6 6" />
    </template>
    <template v-else-if="name === 'plus'">
      <path d="M12 5v14M5 12h14" />
    </template>
    <!-- An eye that is crossed out: the app cannot see this one. -->
    <template v-else-if="name === 'minus-circle'">
      <circle cx="12" cy="12" r="8.5" />
      <path d="M8.5 12h7" />
    </template>
    <template v-else-if="name === 'eye-off'">
      <path d="M2 12s3.5-7 10-7c1.6 0 3 .42 4.22 1.1M22 12s-3.5 7-10 7c-1.6 0-3-.42-4.22-1.1" />
      <path d="M9.9 9.9a3 3 0 0 0 4.2 4.2" />
      <path d="M3 3l18 18" />
    </template>
    <!-- A question mark in a ring: the help. -->
    <template v-else-if="name === 'help'">
      <circle cx="12" cy="12" r="9" />
      <path d="M9.3 9.2a2.8 2.8 0 0 1 5.4 0.9c0 1.9-2.7 2.7-2.7 2.7" />
      <circle cx="12" cy="16.4" r="1.05" fill="currentColor" stroke="none" />
    </template>
    <!-- The two ways a page scrolls: up towards its start, down towards its end. -->
    <template v-else-if="name === 'arrow-up'">
      <path d="M12 19V5" />
      <path d="M6 11l6-6 6 6" />
    </template>
    <template v-else-if="name === 'arrow-down'">
      <path d="M12 5v14" />
      <path d="M6 13l6 6 6-6" />
    </template>
    <!-- The Finder's folder: where an app that is not open is picked. -->
    <template v-else-if="name === 'folder'">
      <path d="M3.5 7.5a2 2 0 0 1 2-2h4l2 2.5h7a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z" />
    </template>
    <template v-else>
      <path d="M6 6l12 12M18 6L6 18" />
    </template>
  </svg>
</template>

<style scoped>
.icon {
  flex: none;
  display: block;
}
</style>
