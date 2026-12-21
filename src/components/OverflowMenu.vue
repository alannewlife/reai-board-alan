<script setup lang="ts">
import { onMounted, onUnmounted, ref } from 'vue'

defineProps<{ label: string }>()
const menu = ref<HTMLDetailsElement | null>(null)
const trigger = ref<HTMLElement | null>(null)

function close() {
  if (menu.value) menu.value.open = false
}

function onFocusOut(event: FocusEvent) {
  if (event.relatedTarget instanceof Node && !menu.value?.contains(event.relatedTarget)) close()
}

function onPointerDown(event: PointerEvent) {
  if (event.target instanceof Node && !menu.value?.contains(event.target)) close()
}

function onEscape(event: KeyboardEvent) {
  if (!menu.value?.open) return
  event.stopPropagation()
  close()
  trigger.value?.focus()
}

onMounted(() => document.addEventListener('pointerdown', onPointerDown))
onUnmounted(() => document.removeEventListener('pointerdown', onPointerDown))
</script>

<template>
  <details ref="menu" class="overflow-menu" @focusout="onFocusOut" @keydown.esc="onEscape">
    <summary ref="trigger" class="icon-btn" :aria-label="label" :title="label">
      <slot name="trigger"><span aria-hidden="true">···</span></slot>
    </summary>
    <div class="overflow-options popup">
      <slot :close="close" />
    </div>
  </details>
</template>

<style scoped>
.overflow-menu { position: relative; flex: none; }
summary { list-style: none; cursor: pointer; font-size: 19px; font-weight: 700; }
summary::-webkit-details-marker { display: none; }
.overflow-options {
  position: absolute;
  z-index: 8;
  top: calc(100% + 5px);
  right: 0;
  width: max-content;
  min-width: 138px;
  padding: 4px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--popup);
  box-shadow: var(--shadow-float);
}
.overflow-options :deep(button) {
  display: block;
  width: 100%;
  padding: 7px 10px;
  border: 0;
  border-radius: 6px;
  background: transparent;
  text-align: left;
  font-size: 12px;
  white-space: nowrap;
}
.overflow-options :deep(button:hover:not(:disabled)) { background: var(--surface-2); }
/* Between kinds of choices in the menu. */
.overflow-options :deep(hr) {
  margin: 4px 6px;
  border: 0;
  border-top: 1px solid var(--border);
}
</style>
