<script setup lang="ts">
import { board } from '../stores/board'
</script>

<template>
  <Transition name="toast">
    <div v-if="board.toast" class="toast popup" :class="board.toast.kind" role="status">{{ board.toast.text }}</div>
  </Transition>
</template>

<style scoped>
.toast {
  position: fixed;
  left: 50%;
  bottom: 28px;
  z-index: 80;
  transform: translateX(-50%);
  max-width: 70vw;
  padding: 10px 18px;
  border-radius: 10px;
  /* A quiet red: a little of the accent stirred into the popup colour, enough to be seen, not to shout. */
  background: color-mix(in srgb, var(--accent) 28%, var(--popup));
  border: 1px solid color-mix(in srgb, var(--accent) 38%, transparent);
  color: var(--text);
  font-size: 13px;
  font-weight: 500;
  box-shadow: var(--shadow-float);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

/* What went wrong: more of the red, in heavier type. */
.toast.error {
  background: color-mix(in srgb, var(--accent) 48%, var(--popup));
  font-weight: 600;
}

.toast-enter-active,
.toast-leave-active {
  transition: opacity 0.18s ease, transform 0.18s ease;
}

.toast-enter-from,
.toast-leave-to {
  opacity: 0;
  transform: translate(-50%, 8px);
}
</style>
