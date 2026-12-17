<script setup lang="ts">
import { computed, ref } from 'vue'
import KeycapRow from './KeycapRow.vue'
import MacKeyboard from './MacKeyboard.vue'
import { EVENT_CODE_TO_MOD, EVENT_CODE_TO_USAGE, MOD_FN } from '../device/protocol'

/**
 * Picks a shortcut two ways: type it in the box, or click it out on the
 * on-screen keyboard. The parent owns `mods` and `usage`.
 */
const props = withDefaults(
  defineProps<{
    mods: number
    usage: number | null
    /** Whether the box gets its own "直接录制" line; off when a heading sits right above. */
    titled?: boolean
    /** Whether `fn` may be picked: only an action the app presses can use it. */
    allowFn?: boolean
  }>(),
  { titled: true, allowFn: false },
)

const emit = defineEmits<{
  'update:mods': [value: number]
  'update:usage': [value: number | null]
}>()

const recording = ref(false)
let start: { mods: number; usage: number | null } | null = null

function beginRecording() {
  start = { mods: props.mods, usage: props.usage }
  recording.value = true
}

/** Modifiers are picked, with nothing they could go with: not a shortcut yet. */
const onlyModifiers = computed(() => props.usage === null && props.mods !== 0)

/** … and `fn` is all of it. */
const onlyFn = computed(() => props.mods === MOD_FN)

function onRecordKeydown(event: KeyboardEvent) {
  event.preventDefault()
  event.stopPropagation()
  if (event.key === 'Escape') {
    if (start) {
      emit('update:mods', start.mods)
      emit('update:usage', start.usage)
    }
    ;(event.target as HTMLElement).blur()
    return
  }
  if (event.repeat) return
  const mod = EVENT_CODE_TO_MOD[event.code]
  const usage = EVENT_CODE_TO_USAGE[event.code]
  if (mod === MOD_FN && !props.allowFn) return
  if (!mod && !usage) return
  if (start && !recorded) {
    clear()
    recorded = true
    if (mod) emit('update:mods', mod)
  } else if (mod) {
    emit('update:mods', props.mods | mod)
  }
  if (usage) emit('update:usage', usage)
}

let recorded = false

function stopRecording() {
  start = null
  recorded = false
  recording.value = false
}

function clear() {
  emit('update:mods', 0)
  emit('update:usage', null)
}
</script>

<template>
  <section class="sheet-group shortcut-picker">
    <div v-if="titled" class="sheet-row-between">
      <h3 class="sheet-group-label">新快捷键</h3>
      <button class="btn" type="button" @click="clear">清空</button>
    </div>
    <div
      class="sheet-record"
      :class="{ recording }"
      tabindex="0"
      role="textbox"
      aria-label="录制快捷键"
      @keydown="onRecordKeydown"
      @focus="beginRecording"
      @blur="stopRecording"
    >
      <KeycapRow v-if="mods !== 0 || usage !== null" tab="shortcut" :mods="mods" :usage="usage" :media-value="null" />
      <span v-else class="sheet-record-placeholder">
        {{ recording ? '请按下快捷键…' : '点击后直接录制' }}
      </span>
      <small v-if="mods !== 0 || usage !== null" class="record-note">{{ recording ? '请按下快捷键…' : '点击可重新录制' }}</small>
    </div>
    <div v-if="!titled" class="sheet-row-between keyboard-heading">
      <span class="sheet-sublabel">点选键盘</span>
      <button class="btn" type="button" @click="clear">清空</button>
    </div>
    <MacKeyboard
      :mods="mods"
      :usage="usage"
      :allow-fn="allowFn"
      @toggle-mod="emit('update:mods', mods ^ $event)"
      @pick="emit('update:usage', $event)"
    />
    <p v-if="onlyModifiers" class="sheet-hint" :class="{ 'hint-short': !onlyFn }">
      <template v-if="onlyFn">只选 fn，就是按一下 Mac 的 fn 键：切到下一个输入法。</template>
      <template v-else>还差一个主键：只选了修饰键，保存不了。再点一个主键。</template>
    </p>
  </section>
</template>

<style scoped>
.shortcut-picker .sheet-record { flex-direction: column; gap: 4px; margin: 8px 0 10px; }
.shortcut-picker .sheet-group-label { margin: 0; }
.record-note { color: var(--text-2); font-size: 11px; }
.keyboard-heading { margin-bottom: 7px; }
/* Why "保存" stays off: said in the accent, so it is not read as small print. */
.hint-short {
  color: var(--accent-text);
}
</style>
