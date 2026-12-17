<script setup lang="ts">
import { MOD_FN, VK_EXTRA_KEYS, VK_ROWS, type VkItem } from '../device/protocol'

const props = defineProps<{
  /** Modifier bits currently selected: the HID ones, plus `fn` where allowed. */
  mods: number
  /** HID usage of the current main key, if any. */
  usage: number | null
  /** Whether `fn` may be picked: only an action the app presses can use it. */
  allowFn?: boolean
}>()

const emit = defineEmits<{
  toggleMod: [bit: number]
  pick: [usage: number]
}>()

function isMainActive(item: VkItem) {
  return item.usage !== undefined && item.usage === props.usage
}

function isModActive(item: VkItem) {
  return item.mod !== undefined && (props.mods & item.mod) !== 0
}

/** A key there is nothing behind, here and now. */
function unusable(item: VkItem): boolean {
  return item.appOnly === true && !props.allowFn
}

function titleOf(item: VkItem): string | undefined {
  if (!unusable(item)) return item.title
  return item.mod === MOD_FN ? 'fn 键盘发不出来；只能由键盘发的键用不了它' : item.title
}

function onKey(item: VkItem) {
  if (unusable(item)) return
  if (item.mod !== undefined) emit('toggleMod', item.mod)
  else if (item.usage !== undefined) emit('pick', item.usage)
}
</script>

<template>
  <div class="vk">
    <div class="rows">
      <div v-for="(row, rowIndex) in VK_ROWS" :key="rowIndex" class="row">
        <template v-for="(item, columnIndex) in row" :key="columnIndex">
          <span v-if="item.type === 'gap'" class="fill" :style="{ flexGrow: item.w }" />
          <button
            v-else
            class="key"
            :class="{
              mod: item.mod !== undefined,
              'mod-active': isModActive(item),
              'main-active': isMainActive(item),
              small: rowIndex === 0,
              unsupported: unusable(item),
            }"
            :style="{ flexGrow: item.w }"
            :title="titleOf(item)"
            :aria-disabled="unusable(item) || undefined"
            type="button"
            @click="onKey(item)"
          >
            {{ item.label }}
          </button>
        </template>
      </div>
    </div>

    <!-- Keys the MacBook keyboard lacks; sized to their text, so nothing is cut off. -->
    <details class="extras">
      <summary>更多按键</summary>
      <div v-for="(row, rowIndex) in VK_EXTRA_KEYS" :key="rowIndex" class="extra-row">
        <button
          v-for="item in row"
          :key="item.usage"
          class="extra"
          :class="{ 'main-active': isMainActive(item) }"
          type="button"
          @click="onKey(item)"
        >
          {{ item.label }}
        </button>
      </div>
    </details>
  </div>
</template>

<style scoped>
.vk {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 12px;
  border-radius: 14px;
  background: var(--surface);
  /* Labels scale with the drawer, as on a real keyboard, so the long ones
     keep their single line even at the narrowest window. `cqw` needs
     Safari 16; older systems keep the fixed size before it. */
  font-size: 13px;
  font-size: clamp(11.5px, 2.06cqw, 13px);
}

.rows {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.row {
  display: flex;
  gap: 4px;
}

.fill,
.key {
  flex-basis: 0;
  min-width: 0;
}

.key {
  height: 36px;
  padding: 0 3px;
  border: 1px solid var(--key-border);
  border-radius: 7px;
  background: var(--key-bg);
  color: var(--text);
  font-size: 1em;
  white-space: pre-line;
  line-height: 1.05;
  overflow: hidden;
  transition: background 0.12s, border-color 0.12s;
}

.key:hover {
  border-color: var(--border-strong);
}

.key.small {
  font-size: 0.93em;
}

/* Modifiers: tinted; a selected one gets the deeper tint. */
.mod {
  border-color: transparent;
  background: var(--accent-soft);
  color: var(--accent-text);
}

.mod:hover {
  border-color: transparent;
}

.mod-active {
  background: var(--accent-soft-strong);
}

/* The current main key is the one solid accent key. */
.main-active,
.main-active:hover {
  border-color: transparent;
  background: var(--accent);
  color: var(--on-accent);
}

/* Present on the MacBook, but nothing can send it from here. */
.unsupported,
.unsupported:hover {
  border-style: dashed;
  background: transparent;
  color: var(--text-3);
  cursor: not-allowed;
}

.extras {
  padding-top: 8px;
  border-top: 1px dashed var(--border);
}

.extras summary { cursor: pointer; font-size: 12px; color: var(--text-2); }

.extra-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
  margin-top: 6px;
}

.extra {
  flex: none;
  height: 30px;
  padding: 0 12px;
  border: 1px solid var(--key-border);
  border-radius: 8px;
  background: var(--key-bg);
  color: var(--text);
  font-size: 0.96em;
  white-space: nowrap;
  transition: background 0.12s, border-color 0.12s;
}

.extra:hover {
  border-color: var(--border-strong);
}
</style>
