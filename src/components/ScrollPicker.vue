<script setup lang="ts">
/**
 * What a `scroll` does: which way, what it scrolls, and how far one turn
 * goes. Three choices, each with what it means under it; the parent keeps the
 * choice. The same in a key's settings and a chord's.
 */
import Icon from './Icon.vue'
import { SCROLL_SPEEDS, type ScrollDirection, type ScrollSpeed, type ScrollTarget } from '../device/protocol'

defineProps<{ direction: ScrollDirection; target: ScrollTarget; speed: ScrollSpeed }>()
const emit = defineEmits<{ 'update:direction': [value: ScrollDirection]; 'update:target': [value: ScrollTarget]; 'update:speed': [value: ScrollSpeed] }>()

const targets: { id: ScrollTarget; label: string; hint: string }[] = [
  { id: 'pointer', label: '鼠标所在位置', hint: '和鼠标滚轮一样，滚指针下面的内容。' },
  {
    id: 'window',
    label: '当前窗口正文区域',
    hint: '滚最前面窗口里输入框正上方的正文，鼠标停在哪里都可以；找不到输入框时，滚窗口里中间偏上的位置。不点击，输入框的焦点、光标、选区和没发出去的文字都保持原样。',
  },
]
</script>

<template>
  <section class="sheet-group">
    <h3 class="sheet-group-label">滚动方向</h3>
    <div class="sheet-segment scroll-choice scroll-ways" role="group" aria-label="滚动方向">
      <button class="sheet-segment-btn" :class="{ active: direction === 'up' }" :aria-pressed="direction === 'up'" type="button" @click="emit('update:direction', 'up')">
        <Icon name="arrow-up" :size="15" />向上滚动
      </button>
      <button class="sheet-segment-btn" :class="{ active: direction === 'down' }" :aria-pressed="direction === 'down'" type="button" @click="emit('update:direction', 'down')">
        <Icon name="arrow-down" :size="15" />向下滚动
      </button>
    </div>

    <h3 class="sheet-group-label">滚动目标</h3>
    <div class="sheet-segment scroll-choice scroll-targets" role="group" aria-label="滚动目标">
      <button
        v-for="option in targets"
        :key="option.id"
        class="sheet-segment-btn"
        :class="{ active: target === option.id }"
        :aria-pressed="target === option.id"
        type="button"
        @click="emit('update:target', option.id)"
      >
        {{ option.label }}
      </button>
    </div>
    <p class="sheet-hint">{{ targets.find((option) => option.id === target)?.hint }}</p>

    <h3 class="sheet-group-label">滚动速度</h3>
    <div class="sheet-segment scroll-choice" role="group" aria-label="滚动速度">
      <button
        v-for="option in SCROLL_SPEEDS"
        :key="option.id"
        class="sheet-segment-btn"
        :class="{ active: speed === option.id }"
        :aria-pressed="speed === option.id"
        :title="`${option.hint}：每格约 ${option.points} px`"
        type="button"
        @click="emit('update:speed', option.id)"
      >
        {{ option.label }}
      </button>
    </div>
    <p class="sheet-hint">每转一格滚动约 {{ SCROLL_SPEEDS.find((option) => option.id === speed)?.points }} px，{{ SCROLL_SPEEDS.find((option) => option.id === speed)?.hint }}。</p>
  </section>
</template>

<style scoped>
/* Each choice fills the line, its buttons sharing it between them; the labels under the headings they belong to. */
.scroll-choice {
  display: flex;
}

/* A heading after a line that explains the choice above it. */
.sheet-hint + .sheet-group-label {
  margin-top: 16px;
}

.scroll-choice .sheet-segment-btn {
  flex: 1;
  min-width: 0;
}

/* An arrow before the words, on the same line. */
.scroll-ways .sheet-segment-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
}

/* The target's names are long; the two of them fill the line between them. */
.scroll-targets .sheet-segment-btn {
  padding-inline: 6px;
}
</style>
