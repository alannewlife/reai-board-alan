<script setup lang="ts">
import { toRef } from 'vue'
import { THEME_WORDS, nextTheme, useTheme } from '../composables/useTheme'
import { useThemeIcon } from '../composables/themeIcon'

// One button for all three settings: a click moves on to the next, the icon shows which is on.
const theme = useTheme()
const { outline, strokes } = useThemeIcon(toRef(theme, 'setting'))
</script>

<template>
  <button
    class="bar-btn"
    type="button"
    :aria-label="`切换主题，现在是${THEME_WORDS[theme.setting].now}`"
    aria-describedby="theme-tip"
    @click="theme.setting = nextTheme(theme.setting)"
  >
    <svg
      class="theme-icon"
      viewBox="0 0 24 24"
      width="20"
      height="20"
      fill="none"
      stroke="currentColor"
      stroke-width="1.8"
      stroke-linecap="round"
      stroke-linejoin="round"
      aria-hidden="true"
    >
      <path :d="outline" />
      <path :d="strokes" />
    </svg>
    <!-- Says what the next click does, as the toggle this is after does. -->
    <span id="theme-tip" class="tip popup" role="tooltip">{{ THEME_WORDS[theme.setting].next }}</span>
  </button>
</template>

<style scoped>
.theme-icon {
  display: block;
  flex: none;
}

/* Under the button: a moment after the pointer rests on it, at once from the keyboard. */
.tip {
  position: absolute;
  top: calc(100% + 6px);
  right: 0;
  z-index: 50;
  padding: 5px 9px;
  border: 1px solid var(--border);
  border-radius: 8px;
  box-shadow: 0 3px 12px rgba(0, 0, 0, 0.1);
  font-size: 12px;
  line-height: 1.5;
  white-space: nowrap;
  pointer-events: none;
  visibility: hidden;
  opacity: 0;
  transform: translateY(-3px);
  transition: opacity 0.15s, transform 0.2s, visibility 0.15s;
}

.bar-btn:hover .tip,
.bar-btn:focus-visible .tip {
  visibility: visible;
  opacity: 1;
  transform: translateY(0);
}

@media (hover: hover) {
  .bar-btn:hover .tip {
    transition-delay: 0.2s;
  }
}

@media (prefers-reduced-motion: reduce) {
  .tip {
    transition: none;
    transform: none;
  }
}
</style>
