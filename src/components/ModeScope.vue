<script setup lang="ts">
import { CHORD_MODES, modeClass } from '../device/protocol'
import type { BoardMode } from '../device/types'
import { board } from '../stores/board'

defineProps<{ modes: BoardMode[] | null }>()
const emit = defineEmits<{ pick: [mode: BoardMode | null] }>()
</script>

<template>
  <div class="scope-row">
    <h3 class="sheet-group-label">生效档位</h3>
    <div class="sheet-segment" role="group" aria-label="生效档位">
      <button class="sheet-segment-btn" type="button" :class="{ active: !modes }"
        :aria-pressed="!modes" @click="emit('pick', null)">所有档位</button>
      <button v-for="mode in CHORD_MODES" :key="mode" class="sheet-segment-btn"
        :class="[modeClass(mode), { active: modes?.includes(mode) }]"
        :aria-pressed="!!modes?.includes(mode)" type="button" @click="emit('pick', mode)">
        <i class="mode-dot" />{{ mode }}<small v-if="mode === board.mode">当前</small>
      </button>
    </div>
  </div>
</template>

<style scoped>
.scope-row { display: flex; align-items: center; justify-content: space-between; gap: 8px; flex-wrap: wrap; margin-bottom: 12px; }
.scope-row h3 { margin: 0; }
small { margin-left: 4px; font-size: 10px; }
.sheet-segment-btn { padding-inline: 8px; }
.sheet-segment-btn.active:not(:first-child) {
  color: var(--mode-text);
  background: color-mix(in srgb, var(--mode-color) 10%, var(--surface));
  border-color: var(--mode-color);
}
</style>
