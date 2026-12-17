<script setup lang="ts">
import { computed, reactive, ref, watch } from 'vue'
import ModeScope from './ModeScope.vue'
import Icon from './Icon.vue'
import KeycapRow from './KeycapRow.vue'
import SelectionHint from './SelectionHint.vue'
import MediaPicker from './MediaPicker.vue'
import ShortcutPicker from './ShortcutPicker.vue'
import { useMoreBelow } from '../composables/useMoreBelow'
import { askConfirm } from '../composables/useConfirm'
import type { BoardMode } from '../device/types'
import {
  CHORD_MAX_HELD,
  HOLDABLE_KEYS,
  TRIGGER_KEYS,
  canHold,
  canTrigger,
  checkChord,
  describeTrigger,
  isFnAlone,
  keyName,
  mediaAction,
  shortcutAction,
  shortcutIsComplete,
  soloBehavior,
  visibleToApp,
  type AppAction,
  type ChordProblem,
  type SoloBehavior,
} from '../device/protocol'
import { board } from '../stores/board'
import { keysFor, chords, keyRuleFor, newChordId } from '../stores/rules'
import { editorEntry } from '../stores/editor'

const props = defineProps<{ id: string | null }>()
const emit = defineEmits<{ saved: [id: string]; removed: []; cancel: [] }>()
const saving = ref(false)
const draftId = ref(newChordId())

type Tab = 'shortcut' | 'media' | 'selection'

const draft = reactive({
  held: [] as number[],
  trigger: null as number | null,
  tab: 'shortcut' as Tab,
  holdSelection: false,
  mods: 0,
  usage: null as number | null,
  mediaValue: null as number | null,
  modes: null as BoardMode[] | null,
  recording: false,
})

const editing = computed(() => chords.all.find((rule) => rule.id === props.id) ?? null)

const recordHint = ref('')
const scope = computed(() => draft.modes?.[0] ?? null)

// Re-seed the editor from the rule whenever the sheet opens for one.
watch(
  () => props.id,
  () => {
    draftId.value = props.id ?? newChordId()
    draft.held = []
    draft.trigger = null
    draft.tab = 'shortcut'
    draft.mods = 0
    draft.usage = null
    draft.holdSelection = false
    draft.mediaValue = null
    draft.modes = board.mode ? [board.mode] : null
    draft.recording = false
    recordHint.value = ''
    const rule = editing.value
    if (!rule) return
    draft.held = [...rule.held]
    draft.trigger = rule.trigger
    draft.modes = rule.modes ? [...rule.modes] : null
    if (rule.action.kind === 'shortcut') {
      draft.tab = 'shortcut'
      draft.mods = rule.action.mods
      // No main key — the `fn` key on its own — is kept here as "none picked".
      draft.usage = rule.action.usage || null
    } else if (rule.action.kind === 'toggle_selection' || rule.action.kind === 'hold_selection') {
      draft.holdSelection = rule.action.kind === 'hold_selection'
      draft.tab = 'selection'
    } else if (rule.action.kind === 'media') {
      draft.tab = 'media'
      draft.mediaValue = rule.action.usage
    } else {
      draft.tab = 'shortcut'
    }
  },
  { immediate: true },
)

const problems = computed<ChordProblem[]>(() =>
  checkChord(
    { held: draft.held, trigger: draft.trigger, modes: draft.modes },
    chords.all.filter((rule) => rule.id !== draftId.value),
    board.bindings,
    keysFor(scope.value),
  ),
)
const errors = computed(() => problems.value.filter((problem) => problem.kind === 'error'))
const canHoldSelection = computed(() => draft.trigger !== null && canHold(draft.trigger))
const hasAction = computed(() => {
  if (draft.tab === 'selection') return !draft.holdSelection || canHoldSelection.value
  return draft.tab === 'shortcut' ? shortcutIsComplete(draft.mods, draft.usage) : draft.mediaValue !== null
})
const canSave = computed(() => errors.value.length === 0 && hasAction.value)

/** A key that is the Mac's `fn` key: held, it holds `fn` down, so it is no chord's key. */
const isFnKey = (index: number) => {
  const rule = keyRuleFor(index, scope.value)
  return rule !== undefined && isFnAlone(rule.action)
}

/**
 * What the keys of this chord do when pressed by themselves. One the app
 * presses acts when let go, so holding it for the chord sets nothing off;
 * one the keyboard sends goes out at once, before the app can say anything.
 */
const solo = computed(() => {
  const keys = [...draft.held, ...(draft.trigger === null ? [] : [draft.trigger])]
  const by: Record<SoloBehavior, string[]> = { app: [], board: [], none: [] }
  keys.forEach((index, i) => {
    if (keyRuleFor(index, scope.value)?.action.kind === 'hold_selection') return
    if (keys.indexOf(index) === i) by[soloBehavior(index, board.bindings[index], keysFor(scope.value))].push(keyName(index))
  })
  return by
})

/** The app sees a key it presses itself (its factory code is on the keyboard, or will be). */
const seenByApp = (index: number) => visibleToApp(index, board.bindings[index]) || keyRuleFor(index, scope.value) !== undefined

function toggleHeld(index: number) {
  if (draft.held.includes(index)) {
    draft.held = draft.held.filter((held) => held !== index)
  } else if (draft.held.length < CHORD_MAX_HELD) {
    draft.held = [...draft.held, index]
    if (draft.trigger === index) draft.trigger = null
  }
}

function pickTrigger(index: number) {
  draft.trigger = draft.trigger === index ? null : index
}

function clearTrigger() {
  draft.held = []
  draft.trigger = null
}

// ----- press it on the board instead of clicking --------------------------------

const recordEl = ref<HTMLElement | null>(null)

// Two keys pressed within this gap count as both held; a key that comes later is the trigger.
const TOGETHER_MS = 200
let lastHeldAt = 0

function startRecording() {
  draft.recording = true
  draft.held = []
  draft.trigger = null
  recordHint.value = ''
}

function onRecordKeydown(event: KeyboardEvent) {
  // Escape leaves the box; the sheet stays open.
  if (event.key !== 'Escape') return
  event.preventDefault()
  event.stopPropagation()
  recordEl.value?.blur()
}

watch(
  () => board.pressed,
  (pressed, previous) => {
    if (!draft.recording) return
    // The `fn` key is left out of chords: pressing it here is holding `fn`, not a chord.
    const arrived = pressed.filter((index) => !previous.includes(index) && !isFnKey(index))
    // Keys that land in one go were pressed together: every one of them is held.
    if (arrived.length > 1 && arrived.every(canHold)) {
      draft.held = [...new Set([...draft.held, ...arrived])].slice(0, CHORD_MAX_HELD)
      lastHeldAt = Date.now()
      return
    }
    if (arrived.length > 0) onArrived(arrived[arrived.length - 1], Date.now())
  },
  { flush: 'sync' },
)

function onArrived(index: number, now: number) {
  if (!canTrigger(index) || isFnKey(index)) return
  const heldNow = board.pressed.filter((held) => held !== index && canHold(held) && !isFnKey(held))
  if (heldNow.length === 0) {
    // Nothing is held yet: a key that can be held starts the chord; a knob turn came too early.
    if (canHold(index)) {
      draft.held = [...draft.held, index].slice(-CHORD_MAX_HELD)
      lastHeldAt = now
    } else {
      recordHint.value = '先按住一个键，再转旋钮。'
    }
    return
  }
  const together = canHold(index) && now - lastHeldAt <= TOGETHER_MS && draft.held.length < CHORD_MAX_HELD
  draft.held = [...new Set([...draft.held, ...heldNow])].slice(0, CHORD_MAX_HELD)
  if (together) {
    draft.held = [...draft.held, index].slice(0, CHORD_MAX_HELD)
    lastHeldAt = now
    return
  }
  draft.trigger = index
  draft.recording = false
  recordHint.value = ''
  recordEl.value?.blur()
}

// ----- save ----------------------------------------------------------------------

function draftAction(): AppAction {
  if (draft.tab === 'selection') return draft.holdSelection ? { kind: 'hold_selection' } : { kind: 'toggle_selection' }
  return draft.tab === 'shortcut' ? shortcutAction(draft.mods, draft.usage ?? 0) : mediaAction(draft.mediaValue ?? 0)
}

async function save() {
  if (!canSave.value || draft.trigger === null || saving.value) return
  saving.value = true
  try {
    const id = draftId.value
    const ok = await editorEntry({
      kind: 'save-chord',
      rule: {
        id,
        held: [...draft.held],
        trigger: draft.trigger,
        action: draftAction(),
        modes: draft.modes,
      },
    })
    if (ok) emit('saved', id)
  } finally {
    saving.value = false
  }
}

async function remove() {
  const rule = editing.value
  if (!rule || saving.value) return
  const ok = await askConfirm({
    title: '删除这个组合？',
    body: `${describeTrigger(rule.held, rule.trigger)} 的组合会从列表里去掉。`,
    okText: '删除',
    danger: true,
  })
  if (!ok) return
  saving.value = true
  try {
    if (await editorEntry({ kind: 'remove-chord', id: rule.id })) emit('removed')
  } finally {
    saving.value = false
  }
}

function pickMedia(value: number) {
  draft.mediaValue = draft.mediaValue === value ? null : value
}

function tryIt() {
  const rule = editing.value
  if (rule) void editorEntry({ kind: 'test-chord', held: rule.held, trigger: rule.trigger })
}

const bodyEl = ref<HTMLElement | null>(null)
const { moreBelow, update: updateMoreBelow } = useMoreBelow(bodyEl, () => [props.id, draft.tab])
</script>

<template>
  <header class="sheet-head">
    <button class="back" :disabled="saving" type="button" @click="emit('cancel')"><Icon name="chevron" :size="16" />组合键</button>
    <h2>{{ editing ? '编辑组合键' : '添加组合键' }}</h2>
  </header>

  <div class="sheet-body-wrap" :class="{ 'more-below': moreBelow }">
    <div ref="bodyEl" class="sheet-body" @scroll.passive="updateMoreBelow" @toggle.capture="updateMoreBelow">
      <ModeScope :modes="draft.modes" @pick="draft.modes = $event ? [$event] : null" />
      <section class="sheet-group">
        <h3 class="sheet-group-label">怎么触发</h3>
        <div
          ref="recordEl"
          class="sheet-record chord-record"
          :class="{ recording: draft.recording }"
          tabindex="0"
          role="textbox"
          aria-label="在键盘上按一遍组合键"
          @keydown="onRecordKeydown"
          @focus="startRecording"
          @blur="draft.recording = false"
        >
          <template v-if="draft.held.length > 0 || draft.trigger !== null">
            <span class="word">按住</span>
            <KeycapRow v-if="draft.held.length > 0" :labels="draft.held.map(keyName)" tinted />
            <KeycapRow v-else :labels="['…']" tinted />
            <span class="word">再</span>
            <KeycapRow v-if="draft.trigger !== null" :labels="[keyName(draft.trigger)]" />
            <KeycapRow v-else :labels="['…']" />
          </template>
          <span v-else class="sheet-record-placeholder">
            {{ draft.recording ? '先按住一个键，再按另一个键…' : '点这里，然后在键盘上按一遍' }}
          </span>
        </div>
        <p class="sheet-hint">{{ recordHint || '两个键要都算“按住”，就几乎同时按下；晚一点按的是触发。也可以直接在下面点选。' }}</p>

        <div class="sheet-row-between">
          <h4 class="sheet-sublabel">先按住<span class="sheet-label-note">可多选，最多 {{ CHORD_MAX_HELD }} 个</span></h4>
          <button class="btn" type="button" @click="clearTrigger">清空</button>
        </div>
        <div class="picks" role="group" aria-label="先按住的键">
          <button
            v-for="key in HOLDABLE_KEYS"
            :key="key.index"
            class="pick"
            :class="{
              active: draft.held.includes(key.index),
              warn: !seenByApp(key.index),
            }"
            :aria-pressed="draft.held.includes(key.index)"
            :disabled="isFnKey(key.index)"
            :title="isFnKey(key.index) ? '现在是 fn 键：按住就是按住 fn，不能参与组合' : undefined"
            type="button"
            @click="toggleHeld(key.index)"
          >
            {{ keyName(key.index) }}
          </button>
        </div>

        <h4 class="sheet-sublabel">再按一下<span class="sheet-label-note">选一个</span></h4>
        <div class="picks" role="group" aria-label="触发的键">
          <button
            v-for="key in TRIGGER_KEYS"
            :key="key.index"
            class="pick"
            :class="{
              active: draft.trigger === key.index,
              warn: !seenByApp(key.index),
            }"
            :aria-pressed="draft.trigger === key.index"
            :disabled="draft.held.includes(key.index) || isFnKey(key.index)"
            :title="isFnKey(key.index) ? '现在是 fn 键：按住就是按住 fn，不能参与组合' : draft.held.includes(key.index) ? '已经在“先按住”里' : undefined"
            type="button"
            @click="pickTrigger(key.index)"
          >
            {{ keyName(key.index) }}
          </button>
        </div>

        <ul v-if="problems.length > 0" class="problems">
          <li v-for="problem in problems" :key="problem.kind + problem.message" :class="problem.kind">
            {{ problem.kind === 'warning' ? '注意：' : '' }}{{ problem.message }}
          </li>
        </ul>
        <p v-if="solo.app.length > 0 && errors.length === 0" class="sheet-hint delayed">
          单独按 {{ solo.app.join('、') }} 在松手时触发；按住它去按组合时，不会先触发它自己的动作。
        </p>
        <p v-if="solo.board.length > 0 && errors.length === 0" class="sheet-hint delayed">
          {{ solo.board.join('、') }} 现在一按就由键盘直接发出去，应用拦不住：组合触发时，它自己的动作也会出来。{{
            board.connection === 'ble' ? '而且蓝牙连接时应用看不到不是出厂设置的键，这个组合不会生效。' : ''
          }}保存这个组合时，它们会改由本应用执行，自己的动作就等到松手再发。
        </p>
      </section>

      <section class="sheet-group">
        <div class="sheet-row-between">
          <h3 class="sheet-group-label">做什么</h3>
          <div class="sheet-segment">
            <button
              class="sheet-segment-btn"
              :class="{ active: draft.tab === 'shortcut' }"
              :aria-pressed="draft.tab === 'shortcut'"
              type="button"
              @click="draft.tab = 'shortcut'"
            >
              快捷键
            </button>
            <button
              class="sheet-segment-btn"
              :class="{ active: draft.tab === 'media' }"
              :aria-pressed="draft.tab === 'media'"
              type="button"
              @click="draft.tab = 'media'"
            >
              多媒体
            </button>
            <button
              class="sheet-segment-btn"
              :class="{ active: draft.tab === 'selection' }"
              :aria-pressed="draft.tab === 'selection'"
              type="button"
              @click="draft.tab = 'selection'"
            >
              选择
            </button>
          </div>
        </div>
        <div class="sheet-group-body">
          <!-- Always pressed by the app, so `fn` is always allowed here. -->
          <ShortcutPicker
            v-if="draft.tab === 'shortcut'"
            :titled="false"
            v-model:mods="draft.mods"
            v-model:usage="draft.usage"
            allow-fn
          />
          <SelectionHint v-else-if="draft.tab === 'selection'" v-model:hold="draft.holdSelection" :can-hold="canHoldSelection" chord />
          <MediaPicker v-else :selected="draft.mediaValue" hint="由本应用在电脑上发出，和键盘上的媒体键效果一样。" @pick="pickMedia" />
        </div>
      </section>


    </div>
  </div>

  <footer class="sheet-foot">
    <button class="btn btn-primary" :disabled="!canSave || saving" type="button" @click="save">保存</button>
    <button v-if="editing && board.access !== null && editing.action.kind !== 'toggle_selection' && editing.action.kind !== 'hold_selection'" class="btn" type="button" :disabled="saving" @click="tryIt">试一下</button>
    <div class="will-send">
      <span class="will-send-label">将按出</span>
      <KeycapRow :action="hasAction ? draftAction() : undefined" />
    </div>
    <button v-if="editing" class="sheet-link is-danger" type="button" :disabled="saving" @click="remove">删除</button>
    <button class="sheet-link" type="button" :disabled="saving" @click="emit('cancel')">取消</button>
  </footer>
</template>

<style scoped>
.back { display: flex; align-items: center; gap: 4px; color: var(--text-2); font-size: 14px; }
.back :deep(svg) { transform: rotate(180deg); }
.back:hover { color: var(--accent-text); }
.chord-record {
  gap: 8px;
  flex-wrap: wrap;
}

.word {
  flex: none;
  font-size: 12.5px;
  color: var(--text-2);
}

.picks {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}

.pick {
  position: relative;
  min-width: 90px;
  height: 36px;
  padding: 0 14px;
  border: 1px solid var(--border);
  border-radius: 9px;
  background: var(--surface);
  color: var(--text);
  font-size: 13px;
  transition: background 0.12s, border-color 0.12s;
}

.pick:hover:not(:disabled) {
  border-color: var(--border-strong);
}

.pick.active {
  border-color: var(--accent);
  background: var(--accent-soft);
  color: var(--accent-text);
  font-weight: 500;
}

.pick:disabled {
  opacity: 0.4;
  cursor: not-allowed;
}

/* The app would not see this key while it is bound like this. */
.pick.warn::after {
  content: '';
  position: absolute;
  top: 5px;
  right: 6px;
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--danger);
}

.problems {
  display: flex;
  flex-direction: column;
  gap: 6px;
  margin: 14px 0 0;
  padding: 0;
  list-style: none;
  font-size: 12.5px;
  line-height: 1.5;
}

.problems .error {
  color: var(--danger);
}

.problems .warning {
  color: var(--text-2);
}

.delayed {
  margin-top: 12px;
}

.sheet-group-body {
  margin-top: 16px;
}

.sheet-link.is-danger {
  color: var(--danger);
}
</style>
