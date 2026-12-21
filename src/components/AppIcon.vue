<script setup lang="ts">
/**
 * An app's icon as the system draws it. Where there is none to be had — a
 * plain browser, an app the system does not know — the app's initial on a
 * plain tile, so the row still has something to catch the eye.
 */
import { computed, ref, watch } from 'vue'
import type { AppInfo } from '../device/types'
import { appIcon } from '../stores/apps'

const props = defineProps<{ app: AppInfo | null; bundleId: string }>()

const url = ref<string | null>(null)
watch(
  () => props.app?.path,
  (path) => {
    url.value = null
    if (path) void appIcon(path).then((icon) => (url.value = icon))
  },
  { immediate: true },
)

const letter = computed(() => (props.app?.name || props.bundleId).trim().charAt(0).toUpperCase())
</script>

<template>
  <img v-if="url" class="app-icon" :src="url" alt="" />
  <span v-else class="app-icon is-placeholder" aria-hidden="true">{{ letter }}</span>
</template>

<style scoped>
.app-icon {
  flex: none;
  display: block;
  width: 22px;
  height: 22px;
  border-radius: 5.5px;
  object-fit: contain;
}

/* As an icon's own tile: a rounded square with the app's initial. */
.is-placeholder {
  display: grid;
  place-items: center;
  background: linear-gradient(180deg, var(--surface-3), var(--border-strong));
  color: var(--text);
  font-size: 12px;
  font-weight: 600;
}
</style>
