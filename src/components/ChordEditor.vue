<script setup lang="ts">
import { computed, reactive, ref, watch } from 'vue'
import ModeScope from './ModeScope.vue'
import Icon from './Icon.vue'
import KeycapRow from './KeycapRow.vue'
import SelectionHint from './SelectionHint.vue'
import MediaPicker from './MediaPicker.vue'
import ProfileBadge from './ProfileBadge.vue'
import ScrollPicker from './ScrollPicker.vue'
import ShortcutPicker from './ShortcutPicker.vue'
import { useMoreBelow } from '../composables/useMoreBelow'
import { askConfirm } from '../composables/useConfirm'
import type { BoardMode } from '../device/types'
import {
  CHORD_MAX_HELD,
  CHORD_MODES,
  HOLDABLE_KEYS,
  TRIGGER_KEYS,
  canHold,
  canTrigger,
  checkChord,
  describeTrigger,
  isFnAlone,
  isOff,
  keyName,
  mediaAction,
  sameAction,
  sameKeys,
  scrollAction,
  shortcutAction,
  shortcutIsComplete,
  soloBehavior,
  turnDirection,
  visibleToApp,
  type AppAction,
  type ChordProblem,
  type ScrollDirection,
  type ScrollSpeed,
  type ScrollTarget,
  type SoloBehavior,
} from '../device/protocol'
import { board } from '../stores/board'
import { chords, defaultHasChord, keyRuleFor, keysFor } from '../stores/rules'
import { editorEntry, editorProfile, editorProfileId, editorProfileName } from '../stores/editor'

const props = defineProps<{ id: string | null }>()
const emit = defineEmits<{ saved: [modes: BoardMode[], switchedOff: boolean]; removed: [message: string]; cancel: [] }>()
const saving = ref(false)

type Tab = 'shortcut' | 'media' | 'selection' | 'scroll'

const draft = reactive({
  held: [] as number[],
  trigger: null as number | null,
  tab: 'shortcut' as Tab,
  holdSelection: false,
  mods: 0,
  usage: null as number | null,
  mediaValue: null as number | null,
  scrollDirection: 'down' as ScrollDirection,
  scrollTarget: 'window' as ScrollTarget,
  scrollSpeed: 'normal' as ScrollSpeed,
  /** The dial positions it is saved for; each gets a rule of its own. */
  modes: [] as BoardMode[],
  recording: false,
})

const opened = computed(() => chords.all.find((rule) => rule.id === props.id) ?? null)

/**
 * The chord opened, wherever it is the same: these keys doing this in every
 * position it does. Saving speaks for all of them — unticking a position
 * takes it out of there — which is what "所有档位" has become.
 */
const group = computed(() => {
  const rule = opened.value
  return rule ? chords.all.filter((other) => sameKeys(other, rule) && sameAction(other.action, rule.action)) : []
})

/** The name of the profile this editor saves to, as the hints say it; '' for the default rules. */
const profileName = computed(() => editorProfileName.value ?? '')
const inProfile = computed(() => editorProfileId.value !== null)
/** The chord being edited comes from the default rules, in some position: saving makes it the profile's own there. */
const inherited = computed(() => group.value.some((rule) => rule.inherited === true))
/** ... or the profile set it itself, in some position. */
const own = computed(() => group.value.some((rule) => rule.inherited === false))
/** ... or switched it off: it is here only to hold the default rules' chord back. */
const off = computed(() => opened.value !== null && isOff(opened.value.action))
/** The default rules have a chord made this way: "恢复继承" has something to give back. */
const overDefault = computed(() => inProfile.value && opened.value !== null && defaultHasChord(opened.value))

const recordHint = ref('')
/** The position the hints about the keys go by: the one being saved for, or where the dial is now. */
const scope = computed(() => (draft.modes.length === 1 ? draft.modes[0] : (board.mode ?? null)))

// Re-seed the editor from the rule whenever the sheet opens for one.
watch(
  () => props.id,
  () => {
    draft.held = []
    draft.trigger = null
    draft.tab = 'shortcut'
    draft.mods = 0
    draft.usage = null
    draft.holdSelection = false
    draft.mediaValue = null
    draft.scrollTarget = 'window'
    draft.scrollSpeed = 'normal'
    draft.modes = board.mode ? [board.mode] : [...CHORD_MODES]
    draft.recording = false
    recordHint.value = ''
    const rule = opened.value
    if (!rule) return
    draft.held = [...rule.held]
    draft.trigger = rule.trigger
    draft.scrollDirection = turnDirection(rule.trigger)
    // Every position this chord is the same in, in the dial's order.
    draft.modes = CHORD_MODES.filter((mode) => group.value.some((other) => other.mode === mode))
    if (rule.action.kind === 'shortcut') {
      draft.tab = 'shortcut'
      draft.mods = rule.action.mods
      // No main key — the `fn` key on its own — is kept here as "none picked".
      draft.usage = rule.action.usage || null
    } else if (rule.action.kind === 'toggle_selection' || rule.action.kind === 'hold_selection') {
      draft.holdSelection = rule.action.kind === 'hold_selection'
      draft.tab = 'selection'
    } else if (rule.action.kind === 'scroll') {
      draft.tab = 'scroll'
      draft.scrollDirection = rule.action.direction
      draft.scrollTarget = rule.action.target
      draft.scrollSpeed = rule.action.speed
    } else if (rule.action.kind === 'media') {
      draft.tab = 'media'
      draft.mediaValue = rule.action.usage
    } else {
      // Switched off: nothing does. Something has to be picked to switch it back on.
      draft.tab = 'shortcut'
    }
  },
  { immediate: true },
)

const problems = computed<ChordProblem[]>(() =>
  checkChord(
    { held: draft.held, trigger: draft.trigger, modes: draft.modes },
    // Not the chord's own rules, nor one switched off: saving takes its place.
    chords.all.filter((rule) => !group.value.includes(rule) && !isOff(rule.action)),
    board.bindings,
    keysFor(scope.value),
  ),
)
const errors = computed(() => problems.value.filter((problem) => problem.kind === 'error'))
const canHoldSelection = computed(() => draft.trigger !== null && canHold(draft.trigger))
const hasAction = computed(() => {
  if (draft.tab === 'selection') return !draft.holdSelection || canHoldSelection.value
  // A scroll is whole as it stands: every choice has one made.
  if (draft.tab === 'scroll') return true
  return draft.tab === 'shortcut' ? shortcutIsComplete(draft.mods, draft.usage) : draft.mediaValue !== null
})
const canSave = computed(() => errors.value.length === 0 && hasAction.value && draft.modes.length > 0)

/**
 * A scroll reads on the way the knob is turned: the left turn up the page,
 * the right turn down it. So the direction follows the trigger while a scroll
 * is what is being picked — until the chord is one already, and says its own.
 */
function pickTab(tab: Tab) {
  if (tab === 'scroll' && draft.tab !== 'scroll' && opened.value?.action.kind !== 'scroll') {
    draft.scrollDirection = turnDirection(draft.trigger ?? 1)
  }
  draft.tab = tab
}

// As it happens, not a moment later: the chord being re-seeded names its own way before it turns the tab to scrolling.
watch(
  () => draft.trigger,
  (trigger) => {
    if (draft.tab === 'scroll' && trigger !== null) draft.scrollDirection = turnDirection(trigger)
  },
  { flush: 'sync' },
)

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
  if (draft.tab === 'scroll') return scrollAction(draft.scrollDirection, draft.scrollTarget, draft.scrollSpeed)
  return draft.tab === 'shortcut' ? shortcutAction(draft.mods, draft.usage ?? 0) : mediaAction(draft.mediaValue ?? 0)
}

async function save() {
  if (!canSave.value || draft.trigger === null || saving.value) return
  saving.value = true
  try {
    // What is picked goes to every position ticked, and to no other: there the chord as it was goes.
    const rule = opened.value
    const before = rule ? { held: rule.held, trigger: rule.trigger, action: rule.action } : null
    const modes = [...draft.modes]
    const result = await editorEntry<{ switchedOff: boolean }>({
      kind: 'set-chord',
      before,
      after: { held: [...draft.held], trigger: draft.trigger, action: draftAction(), modes },
      profile: editorProfileId.value,
    })
    if (result) emit('saved', modes, result.switchedOff)
  } finally {
    saving.value = false
  }
}

/**
 * Takes the chord away. In the default rules that is the end of it; in an
 * application profile it is switched off where the default rules have it —
 * it stays in the list as switched off, and "恢复继承" brings it back.
 */
async function remove() {
  const rule = opened.value
  if (!rule || saving.value) return
  const trigger = describeTrigger(rule.held, rule.trigger)
  const ok = await askConfirm(
    inProfile.value
      ? {
          title: `在「${profileName.value}」里关掉这个组合？`,
          body: `${trigger} 在这个方案里不再生效，默认方案里不变；之后可以「恢复继承」。`,
          okText: '关掉',
          danger: true,
        }
      : { title: '删除这个组合？', body: `${trigger} 的组合会从列表里去掉。`, okText: '删除', danger: true },
  )
  if (!ok) return
  saving.value = true
  try {
    const result = await editorEntry<{ switchedOff: boolean }>({
      kind: 'set-chord',
      before: { held: rule.held, trigger: rule.trigger, action: rule.action },
      after: null,
      profile: editorProfileId.value,
    })
    if (result) emit('removed', result.switchedOff ? `已在「${profileName.value}」里关掉` : '已删除组合键')
  } finally {
    saving.value = false
  }
}

/** Takes the profile's own say on these keys away, in every position: the default rules' chord is back. */
async function restoreInherited() {
  const rule = opened.value
  if (!rule || saving.value) return
  saving.value = true
  try {
    if (await editorEntry({ kind: 'restore-chord', keys: { held: rule.held, trigger: rule.trigger }, profile: editorProfileId.value ?? '' })) {
      emit('removed', '已恢复继承')
    }
  } finally {
    saving.value = false
  }
}

function pickMedia(value: number) {
  draft.mediaValue = draft.mediaValue === value ? null : value
}

function tryIt() {
  const rule = opened.value
  if (rule) void editorEntry({ kind: 'test-chord', held: rule.held, trigger: rule.trigger, profile: editorProfileId.value })
}

const bodyEl = ref<HTMLElement | null>(null)
const { moreBelow, update: updateMoreBelow } = useMoreBelow(bodyEl, () => [props.id, draft.tab])
</script>

<template>
  <header class="sheet-head">
    <button class="back" :disabled="saving" type="button" @click="emit('cancel')"><Icon name="chevron" :size="16" />组合键</button>
    <h2>
      {{ opened ? '编辑组合键' : '添加组合键' }}
      <!-- Whose settings these are, in the profile's color as on the home page; the header never scrolls away. -->
      <ProfileBadge :profile="editorProfile" note="默认方案" />
    </h2>
  </header>

  <div class="sheet-body-wrap" :class="{ 'more-below': moreBelow }">
    <div ref="bodyEl" class="sheet-body" @scroll.passive="updateMoreBelow" @toggle.capture="updateMoreBelow">
      <ModeScope :modes="draft.modes" multi @modes="draft.modes = $event" />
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

        <p v-if="inherited" class="sheet-hint profile-note">
          这个组合继承自默认方案。保存后，勾选的档位都成为「{{ profileName }}」的专属设置；没勾选的档位在这里关掉。默认方案里同样的按键不变。
        </p>
        <p v-else-if="inProfile && own" class="sheet-hint profile-note">
          <template v-if="off">这个组合在「{{ profileName }}」里已关掉，不生效。选好动作、勾上档位再保存，它就回来；「恢复继承」也可以。</template>
          <template v-else>这是「{{ profileName }}」的专属设置，取代了默认方案里同样的按键。「恢复继承」会去掉它，默认方案的组合重新生效。</template>
        </p>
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
            <button
              class="sheet-segment-btn"
              :class="{ active: draft.tab === 'scroll' }"
              :aria-pressed="draft.tab === 'scroll'"
              type="button"
              @click="pickTab('scroll')"
            >
              滚动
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
          <ScrollPicker
            v-else-if="draft.tab === 'scroll'"
            v-model:direction="draft.scrollDirection"
            v-model:target="draft.scrollTarget"
            v-model:speed="draft.scrollSpeed"
          />
          <MediaPicker v-else :selected="draft.mediaValue" hint="由本应用在电脑上发出，和键盘上的媒体键效果一样。" @pick="pickMedia" />
        </div>
      </section>


    </div>
  </div>

  <footer class="sheet-foot">
    <button class="btn btn-primary" :disabled="!canSave || saving" type="button" :title="`保存到${editorProfile?.name ?? '默认方案'}`" @click="save">
      保存到<span class="save-target">{{ editorProfile?.name ?? '默认方案' }}</span>
    </button>
    <button v-if="opened && board.access !== null && !off && opened.action.kind !== 'toggle_selection' && opened.action.kind !== 'hold_selection'" class="btn" type="button" :disabled="saving" @click="tryIt">试一下</button>
    <div class="will-send">
      <span class="will-send-label">{{ draft.tab === 'scroll' ? '将执行' : '将按出' }}</span>
      <KeycapRow :action="hasAction ? draftAction() : undefined" />
    </div>
    <button v-if="overDefault && own" class="sheet-link" type="button" :disabled="saving" title="去掉这个方案的专属设置，默认方案的组合重新生效" @click="restoreInherited">恢复继承</button>
    <!-- In a profile a chord taken from the default rules cannot simply be deleted: it is switched off there. -->
    <button v-else-if="opened && !off" class="sheet-link is-danger" type="button" :disabled="saving" @click="remove">{{ inProfile && !own ? '关掉' : '删除' }}</button>
    <button class="sheet-link" type="button" :disabled="saving" @click="emit('cancel')">取消</button>
  </footer>
</template>

<style scoped>
/* The sheet's name, then whose settings these are, side by side. */
.sheet-head h2 {
  display: flex;
  align-items: center;
  gap: 10px;
}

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

.profile-note {
  margin-top: 14px;
}
</style>
