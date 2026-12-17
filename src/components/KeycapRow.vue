<script setup lang="ts">
import { computed } from 'vue'
import { actionParts, describeDraft, shortcutParts, type AppAction } from '../device/protocol'

/**
 * A binding drawn as a row of keycaps: `⌘` `+` `Tab`, or a single media cap.
 * With `labels` it draws fixed captions instead, e.g. the keys of a chord.
 */
const props = withDefaults(
  defineProps<{
    tab?: 'shortcut' | 'media'
    mods?: number
    usage?: number | null
    mediaValue?: number | null
    /** A whole action the app presses; draws that instead of `tab`/`mods`/… */
    action?: AppAction
    /** Fixed captions, one per cap. */
    labels?: string[]
    /** Tints every cap, the way a key that is held is shown. */
    tinted?: boolean
  }>(),
  { tab: 'shortcut', mods: 0, usage: null, mediaValue: null, action: undefined, labels: undefined, tinted: false },
)

const isShortcut = computed(() => (props.action ? props.action.kind === 'shortcut' : props.tab === 'shortcut'))

const caps = computed(() => {
  if (props.labels) return props.labels
  if (props.action) return actionParts(props.action)
  if (isShortcut.value) return shortcutParts(props.mods, props.usage)
  const label = describeDraft('media', 0, null, props.mediaValue)
  return label ? [label] : []
})

/** A modifier with nothing after it — `fn` on its own — is drawn as the modifier it is. */
const loneMod = computed(() =>
  props.action ? props.action.kind === 'shortcut' && props.action.usage === 0 : props.usage === null && props.mods !== 0,
)
</script>

<template>
  <div class="row">
    <template v-for="(cap, index) in caps" :key="index">
      <span v-if="isShortcut && caps.length > 1 && index === caps.length - 1" class="plus">+</span>
      <span class="cap" :class="{ mod: tinted || (isShortcut && (caps.length > 1 ? index < caps.length - 1 : loneMod)) }">{{ cap }}</span>
    </template>
    <span v-if="caps.length === 0" class="empty">—</span>
  </div>
</template>

<style scoped>
.row {
  display: flex;
  align-items: center;
  gap: 6px;
  min-height: 26px;
}

.cap {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 26px;
  height: 26px;
  padding: 0 8px;
  border: 1px solid var(--key-border);
  border-radius: 6px;
  background: var(--key-bg);
  box-shadow: var(--key-shadow);
  color: var(--text);
  font-size: 13px;
  font-weight: 600;
  white-space: nowrap;
}

.cap.mod {
  border-color: transparent;
  background: var(--accent-soft-strong);
  box-shadow: none;
  color: var(--accent-text);
}

.plus {
  color: var(--text-3);
  font-size: 12px;
}

.empty {
  color: var(--text-3);
}
</style>
