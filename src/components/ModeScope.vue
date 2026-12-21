<script setup lang="ts">
import { computed } from 'vue'
import { CHORD_MODES, modeClass } from '../device/protocol'
import type { BoardMode } from '../device/types'
import { board } from '../stores/board'

/**
 * `multi`: several positions can be ticked at once, and "全部" ticks every
 * one — what is saved goes to each, and is each position's own from then on.
 * At least one stays ticked. Without it, one position is picked, or "所有档位"
 * for all of them at once.
 */
const props = defineProps<{ modes: BoardMode[] | null; multi?: boolean }>()
const emit = defineEmits<{ pick: [mode: BoardMode | null]; modes: [modes: BoardMode[]] }>()

const every = computed(() => CHORD_MODES.every((mode) => props.modes?.includes(mode)))

function pick(mode: BoardMode) {
  if (!props.multi) {
    emit('pick', mode)
    return
  }
  const modes = props.modes ?? []
  // At least one stays ticked: a setting is for somewhere.
  const next = modes.includes(mode) && modes.length > 1 ? modes.filter((other) => other !== mode) : [...modes, mode]
  // In the dial's order, whatever order they were ticked in.
  emit('modes', CHORD_MODES.filter((other) => next.includes(other)))
}
</script>

<template>
  <div class="scope-row">
    <h3 class="sheet-group-label">生效档位</h3>
    <div class="sheet-segment" role="group" aria-label="生效档位">
      <button class="sheet-segment-btn" type="button" :class="{ active: multi ? every : !modes }"
        :aria-pressed="multi ? every : !modes" @click="multi ? emit('modes', [...CHORD_MODES]) : emit('pick', null)">{{ multi ? '全部' : '所有档位' }}</button>
      <button v-for="mode in CHORD_MODES" :key="mode" class="sheet-segment-btn"
        :class="[modeClass(mode), { active: modes?.includes(mode) }]"
        :aria-pressed="!!modes?.includes(mode)" type="button" @click="pick(mode)">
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
