<script setup lang="ts">
import MediaIcon from './MediaIcon.vue'
import { MEDIA_GROUPS } from '../device/protocol'

/**
 * The standard media keys, one row per kind. The parent keeps the choice:
 * picking the selected key again is how it gets unselected.
 */
withDefaults(
  defineProps<{
    selected: number | null
    /** The line under the keys; it says who sends them. */
    hint?: string
  }>(),
  { hint: '由 Alan 在电脑上执行。再次点击已选的动作可取消选择。' },
)

const emit = defineEmits<{ pick: [usage: number] }>()
</script>

<template>
  <div class="media-rows">
    <div v-for="group in MEDIA_GROUPS" :key="group.name" class="media-row">
      <span class="media-row-label">{{ group.name }}</span>
      <div class="opt-grid" role="group" :aria-label="group.name">
        <button
          v-for="option in group.options"
          :key="option.usage"
          class="opt"
          :class="{ active: selected === option.usage }"
          :aria-pressed="selected === option.usage"
          type="button"
          @click="emit('pick', option.usage)"
        >
          <MediaIcon :usage="option.usage" />
          {{ option.label }}
        </button>
      </div>
    </div>
  </div>
  <p class="sheet-hint media-hint">{{ hint }}</p>
</template>

<style scoped>
.media-hint {
  margin-top: 14px;
}

.opt-grid {
  display: flex;
  flex: 1;
  gap: 10px;
  min-width: 0;
}

/* One line per kind of media key: 播放, 音量, 亮度. */
.media-row {
  display: flex;
  align-items: center;
  gap: 14px;
}

.media-row + .media-row {
  margin-top: 10px;
}


.opt {
  flex: 1;
  display: flex;
  flex-direction: column;
  justify-content: center;
  align-items: center;
  gap: 7px;
  height: 86px;
  box-shadow: var(--shadow-card);
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--surface);
  color: var(--text);
  font-size: 13px;
}

.opt:hover { border-color: var(--border-strong); }
.opt:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
.opt:active { transform: translateY(1px); }
.opt.active {
  border-color: var(--accent);
  background: var(--accent-soft);
  color: var(--accent-text);
  font-weight: 500;
}

.media-row-label {
  flex: none;
  width: 2.6em;
  font-size: 13px;
  color: var(--text-2);
}
</style>
