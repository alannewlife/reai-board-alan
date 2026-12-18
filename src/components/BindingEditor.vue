<script setup lang="ts">
import { computed, onBeforeUnmount, reactive, ref, watch } from 'vue'
import ModeScope from './ModeScope.vue'
import type { BoardMode } from '../device/types'
import Icon from './Icon.vue'
import KeycapRow from './KeycapRow.vue'
import SelectionHint from './SelectionHint.vue'
import MediaPicker from './MediaPicker.vue'
import ShortcutPicker from './ShortcutPicker.vue'
import { useMoreBelow } from '../composables/useMoreBelow'
import {
  KEY_CLASS,
  KEY_DEFS,
  MEDIA_OPTIONS,
  MOD_FN,
  REAI_STANDARD_EQUIVALENT,
  appMustPress,
  appSeesKey,
  canAppPress,
  canHold,
  describeKey,
  isFactoryKey,
  makeShortcut,
  mediaAction,
  shortcutAction,
  shortcutIsComplete,
  splitShortcut,
  visibleToApp,
  type AppAction,
  type KeyBinding,
} from '../device/protocol'
import { board } from '../stores/board'
import { closeEditor, editorEntry } from '../stores/editor'
import { appKeys, chords, keyRuleFor, keysFor } from '../stores/rules'

type Tab = 'shortcut' | 'media' | 'selection'

const draft = reactive({
  tab: 'shortcut' as Tab,
  holdSelection: false,
  mods: 0,
  usage: null as number | null,
  mediaValue: null as number | null,
})

const props = defineProps<{ index: number }>()
const keyDef = computed(() => KEY_DEFS[props.index])
const saving = ref(false)
const scope = ref<BoardMode | null>(null)
const scoped = computed(() => byApp.value && props.index < 9)
const exact = computed(() => appKeys.all.find(rule => rule.index === props.index && (rule.mode ?? null) === scope.value))
const overrides = computed(() => appKeys.all.filter(rule => rule.index === props.index && rule.mode).map(rule => rule.mode))
watch(() => props.index, index => { scope.value = index < 9 ? board.mode : null }, { immediate: true })
let active = true
onBeforeUnmount(() => { active = false })

/** What the key does now: by a rule the app presses, or by what is on the keyboard. */
const current = computed(() =>
  keyDef.value ? describeKey(keyDef.value.index, board.bindings[keyDef.value.index], keysFor(scope.value)) : null,
)
const currentState = computed(() => {
  const binding = current.value
  if (!binding || binding.title === '—') return '尚未读取'
  if (!binding.bound) return '无功能'
  return isFactoryKey(props.index, board.bindings[props.index], keysFor(scope.value)) ? '出厂功能' : '自定义功能'
})

/** Whether a chord holds this key down while its trigger is pressed. */
const heldInChord = computed(() => {
  const def = keyDef.value
  return def !== null && chords.all.some(rule => rule.held.includes(def.index) && (!rule.modes || (scope.value && rule.modes.includes(scope.value))))
})

/**
 * Who carries this key out is not asked of anyone (`appMustPress`): the app
 * presses every key it can; only the CHAT position is left to the keyboard.
 */
const byApp = computed(() => keyDef.value !== null && appMustPress(keyDef.value.index))

/** Why the app presses it, when there is more to say than "it always does". */
const whyApp = computed(() => {
  const action = draftAction()
  if (action.kind === 'hold_selection' || action.kind === 'toggle_selection') return '选择状态由 Alan 管理'
  if (action.kind === 'shortcut' && (action.mods & MOD_FN) !== 0) return '键盘发不出 fn'
  if (heldInChord.value) return '它要被按住去组组合键，自己的动作得等松手才发，按住它也不会一直按着'
  return '这样 USB 和蓝牙下都能用'
})

/** The CHAT position of the dial: never pressed, so there is nothing for the app to answer. */
const keyboardOnly = computed(() => keyDef.value !== null && !canAppPress(keyDef.value.index))

function seedFromAction(action: AppAction) {
  if (action.kind === 'shortcut') {
    draft.tab = 'shortcut'
    draft.mods = action.mods
    // No main key — the `fn` key on its own — is kept here as "none picked".
    draft.usage = action.usage || null
  } else if (action.kind === 'toggle_selection' || action.kind === 'hold_selection') {
    draft.holdSelection = action.kind === 'hold_selection'
    draft.tab = 'selection'
  } else if (action.kind === 'media') {
    draft.tab = 'media'
    draft.mediaValue = action.usage
  } else {
    // Mapped to nothing: nothing is picked until something new is.
    draft.tab = 'shortcut'
  }
}

// Re-seed the editor from the key's current state whenever another key opens.
watch(
  [() => props.index, scope],
  ([index]) => {
    draft.mods = 0
    draft.usage = null
    draft.holdSelection = false
    draft.mediaValue = null
    const rule = keyRuleFor(index, scope.value)
    if (rule) {
      seedFromAction(rule.action)
      return
    }
    const binding = board.bindings[index]
    if (binding?.keyClass === KEY_CLASS.KEYBOARD) {
      const shortcut = splitShortcut(binding.keyValue)
      draft.tab = 'shortcut'
      draft.mods = shortcut.mods
      draft.usage = shortcut.usage || null
    } else if (binding?.keyClass === KEY_CLASS.MEDIA) {
      const usage = MEDIA_OPTIONS.find((option) => option.usage === binding.keyValue)?.usage
      // A private ReAI volume code starts out with the matching system media
      // key picked, so "保存" alone frees this key from the ReAI desktop app.
      const equivalent = REAI_STANDARD_EQUIVALENT[binding.keyValue]
      if (usage !== undefined || equivalent !== undefined) {
        draft.tab = 'media'
        draft.mediaValue = usage ?? equivalent ?? null
      } else {
        draft.tab = 'shortcut'
      }
    } else {
      draft.tab = 'shortcut'
    }
  },
  { immediate: true },
)

const canHoldSelection = computed(() => canHold(props.index))
const canSave = computed(() => {
  if (draft.tab === 'selection') return !draft.holdSelection || canHoldSelection.value
  return draft.tab === 'shortcut' ? shortcutIsComplete(draft.mods, draft.usage) : draft.mediaValue !== null
})

/** The draft is `fn` on its own: this key becomes the Mac's `fn` key. */
const isFnKeyDraft = computed(
  () => byApp.value && draft.tab === 'shortcut' && draft.usage === null && draft.mods === MOD_FN,
)

/**
 * A key whose action is down for as long as the key is: pressed by the app,
 * on its own, and mapped to something. The `fn` key has a paragraph of its
 * own, and a key a chord holds acts when it is let go, so neither is this.
 */
const followsTheKey = computed(() => draft.tab !== 'selection' && byApp.value && !heldInChord.value && !isFnKeyDraft.value && canSave.value)

/** The chords this key is in. A key that becomes the `fn` key cannot stay in them. */
const chordsUsingKey = computed(() => {
  const def = keyDef.value
  return def === null ? [] : chords.all.filter((rule) => rule.held.includes(def.index) || rule.trigger === def.index)
})

/** Whether the app sees this key being pressed right now. */
const unseenNow = computed(() => keyDef.value !== null && !appSeesKey(keyDef.value.index, board.bindings[keyDef.value.index], keysFor(scope.value)))

/** The binding the draft stands for, as the keyboard would store it: for a key it sends itself. */
function draftBinding(): KeyBinding {
  return draft.tab === 'shortcut'
    ? makeShortcut(draft.mods, draft.usage ?? 0)
    : { keyClass: KEY_CLASS.MEDIA as number, keyValue: draft.mediaValue ?? 0 }
}

/**
 * True when saving the draft as it stands would leave the key on a code the
 * app cannot see. That can only happen to the CHAT position, the one key the
 * app can never take over.
 */
const hidesKey = computed(() => {
  const def = keyDef.value
  if (def === null || byApp.value || !canSave.value || unseenNow.value) return false
  return !visibleToApp(def.index, draftBinding())
})

/** What that costs, in full; the footer shows the short form of it. */
const UNSEEN_BY_SAVING =
  '这样保存后本应用就看不到这个键了：首页上按它不会亮，组合键里也用不了。想让本应用看得到它，只能保持出厂设置。'

/** Whether the key is as it left the factory, so that there is nothing to put back. */
const isFactory = computed(() => keyDef.value !== null && isFactoryKey(keyDef.value.index, board.bindings[keyDef.value.index], appKeys.all))
const canRemoveScope = computed(() => !!exact.value && (scope.value !== null || overrides.value.length > 0))

/** "恢复出厂" is only waiting for the keyboard then; nothing more to ask for. */
const restorePending = computed(() => keyDef.value !== null && appKeys.pending.includes(keyDef.value.index))
const canRestoreFactory = computed(() => restorePending.value
  ? appKeys.all.some(rule => rule.index === props.index)
  : !isFactory.value)

/** True while the draft is the system media key matching a stored private ReAI code. */
const offersEquivalent = computed(() => {
  const binding = keyDef.value ? board.bindings[keyDef.value.index] : undefined
  return (
    binding?.keyClass === KEY_CLASS.MEDIA &&
    draft.tab === 'media' &&
    draft.mediaValue === REAI_STANDARD_EQUIVALENT[binding.keyValue]
  )
})

function draftAction(): AppAction {
  if (draft.tab === 'selection') return draft.holdSelection ? { kind: 'hold_selection' } : { kind: 'toggle_selection' }
  return draft.tab === 'shortcut' ? shortcutAction(draft.mods, draft.usage ?? 0) : mediaAction(draft.mediaValue ?? 0)
}

// In a short window the body scrolls; fade its bottom edge while more is below.
const bodyEl = ref<HTMLElement | null>(null)
const { moreBelow, update: updateMoreBelow } = useMoreBelow(bodyEl, () => [
  props.index,
  draft.tab,
  hidesKey.value,
  isFnKeyDraft.value,
])

/** "试一下" only where the app is the one that presses. */
const canTry = computed(() => board.access !== null && byApp.value && draft.tab !== 'selection')

function pickMedia(value: number) {
  draft.mediaValue = draft.mediaValue === value ? null : value
}

async function commit(entry: Parameters<typeof editorEntry>[0]) {
  if (saving.value) return
  saving.value = true
  try {
    if (await editorEntry(entry) && active) closeEditor()
  } finally {
    saving.value = false
  }
}

function save() {
  if (!canSave.value) return
  const index = props.index
  if (byApp.value) void commit({ kind: 'save-app-key', index, mode: scope.value, action: draftAction() })
  else void commit({ kind: 'save-board-key', index, binding: draftBinding() })
}

function disable() {
  void commit({ kind: 'disable-key', mode: scope.value, index: props.index })
}

function restoreKey(mode: BoardMode | null | 'all') {
  void commit({ kind: 'restore-key', mode, index: props.index })
}

function tryIt() {
  if (canSave.value) void editorEntry({ kind: 'test-key', action: draftAction() })
}
</script>

<template>
  <header class="sheet-head">
    <h2>{{ keyDef.name }} <span>按键设置</span></h2>
    <!-- What the key should do; always in reach, whatever the body shows. -->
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
        v-if="byApp"
        class="sheet-segment-btn"
        :class="{ active: draft.tab === 'selection' }"
        :aria-pressed="draft.tab === 'selection'"
        type="button"
        @click="draft.tab = 'selection'"
      >
        选择
      </button>
    </div>
    <button class="icon-btn" aria-label="关闭" type="button" :disabled="saving" @click="closeEditor">
      <Icon name="close" />
    </button>
  </header>

  <div class="sheet-body-wrap" :class="{ 'more-below': moreBelow }">
    <div ref="bodyEl" class="sheet-body" @scroll.passive="updateMoreBelow" @toggle.capture="updateMoreBelow">
      <p v-if="current?.kind === 'script'" class="sheet-notice">
        这个键现在是脚本绑定（{{ current.title }}）。保存新的绑定会替换它。
      </p>
      <p v-else-if="current?.kind === 'reai' || current?.kind === 'ai-voice'" class="sheet-notice">
        现在是“{{ current.title }}”，需要 ReAI 桌面端执行。{{
          offersEquivalent ? '已选好对应的系统媒体键，点“保存”就换过来。' : '重新选一个并保存，就会替换它。'
        }}
      </p>
      <p v-else-if="unseenNow" class="sheet-notice">
        本应用现在看不到这个键：它被改成了“{{ current?.title }}”，不是出厂设置。首页上按它不会亮，组合键里也用不了。{{
          keyboardOnly ? '点“恢复出厂”，它就回来了。' : '重新保存一次这个键，或点“恢复出厂”，它就回来了。'
        }}
      </p>

      <ModeScope v-if="scoped" :modes="scope ? [scope] : null" @pick="scope = $event" />
      <p v-if="scoped && !scope && overrides.length" class="sheet-hint">已有单独映射的 {{ overrides.join('、') }} 档优先使用各自的设置。</p>
      <div class="binding-context">
        <p>
          当前功能 <strong>{{ currentState }}</strong><template v-if="current?.bound"> · {{ current.title }}</template>
          <small v-if="scope && !exact && keyRuleFor(props.index, scope)">（沿用所有档位的设置）</small>
        </p>
        <button
          v-if="canRemoveScope"
          class="inline-link"
          :disabled="board.busy || saving"
          type="button"
          :title="scope ? '移除本档的单独设置，回到所有档位的设置' : '移除所有档位的默认设置，保留各档的单独设置'"
          @click="restoreKey(scope)"
        >
          {{ scope ? '沿用所有档位的设置' : '清除所有档位的默认设置' }}
        </button>
        <details class="mapping-help">
          <summary>工作原理</summary>
          <p v-if="keyboardOnly" class="sheet-hint">CHAT 档只能由键盘自身发送，无法使用 fn。</p>
          <p v-else class="sheet-hint">由本应用在电脑上按出来（{{ whyApp }}）。键盘上的这个键保持出厂设置。</p>
          <p v-if="followsTheKey" class="sheet-hint">电脑上的键跟随实体按键一起按下和松开。</p>
          <template v-if="scoped">
            <p class="sheet-hint">设为无功能：单按这个键时不触发动作。选中单独档位时，只影响这一档。</p>
            <p class="sheet-hint">沿用所有档位的设置：清除这一档的单独设置。「所有档位」也没设置时，用出厂功能。</p>
          </template>
          <p class="sheet-hint">恢复出厂：清除这个键在所有档位的自定义设置。</p>
        </details>
      </div>
      <p v-if="byApp && board.access === false" class="sheet-notice">
        改过的按键需要「辅助功能」权限才能执行。
        <button class="inline-link" type="button" @click="editorEntry({ kind: 'request-access' })">去授权</button>
      </p>
      <p v-if="isFnKeyDraft" class="sheet-hint">
        只选 fn：这个键就是 Mac 的 fn 键。按一下就松，切到下一个输入法；按住不放，就是一直按着 fn
        （输入法可以据此做“按住说话”，豆包输入法就是这样）。它不能再参与组合键。{{
          chordsUsingKey.length > 0 ? `保存后，用到它的 ${chordsUsingKey.length} 个组合在 fn 生效的档位暂停使用。` : ''
        }}
      </p>
      <ShortcutPicker
        v-if="draft.tab === 'shortcut'"
        v-model:mods="draft.mods"
        v-model:usage="draft.usage"
        :allow-fn="!keyboardOnly"
      />
      <SelectionHint v-else-if="draft.tab === 'selection'" v-model:hold="draft.holdSelection" :can-hold="canHoldSelection" />
      <section v-else class="sheet-group">
        <h3 class="sheet-group-label">标准多媒体</h3>
        <MediaPicker :selected="draft.mediaValue" :hint="keyboardOnly ? '由键盘直接发送。再次点击已选的动作可取消选择。' : undefined" @pick="pickMedia" />
      </section>

      <!-- Read right before "保存": what saving would cost. -->
      <p v-if="hidesKey" class="sheet-notice will-hide">{{ UNSEEN_BY_SAVING }}</p>
    </div>
  </div>

  <footer class="sheet-foot">
    <button class="btn btn-primary" :disabled="!canSave || board.busy || saving" type="button" @click="save">保存自定义功能</button>
    <button
      v-if="canTry"
      class="btn"
      :disabled="!canSave || board.busy || saving"
      type="button"
      title="现在就按一次这个动作"
      @click="tryIt"
    >
      试一下
    </button>
    <!-- What "保存" will do, right beside it; the footer never scrolls away. -->
    <div class="will-send">
      <span class="will-send-label">{{ byApp ? '将按出' : '将发送' }}</span>
      <KeycapRow :action="canSave ? draftAction() : undefined" />
      <!-- The same warning as in the body, where it cannot scroll out of sight. -->
      <span v-if="hidesKey" class="will-unseen" :title="UNSEEN_BY_SAVING">
        <Icon name="eye-off" :size="14" />
        应用未识别
      </span>
    </div>
    <button
      class="sheet-link"
      :disabled="board.busy || saving"
      type="button"
      :title="scope ? '在本档单按这个键时不执行动作' : '默认单按时不执行动作，各档的单独设置优先'"
      @click="disable"
    >
      设为无功能
    </button>
    <button
      class="sheet-link"
      :disabled="board.busy || saving || !canRestoreFactory"
      type="button"
      :title="restorePending && !canRestoreFactory ? '连上键盘后自动改回' : '清除这个键在所有档位的映射'"
      @click="restoreKey('all')"
    >
      恢复出厂
    </button>
    <button class="sheet-link" :disabled="saving" type="button" @click="closeEditor">取消</button>
  </footer>
</template>

<style scoped>
.sheet-head h2 span {
  margin-inline-start: 6px;
  color: var(--text-2);
  font-size: 13px;
  font-weight: 500;
}

.binding-context {
  margin-bottom: 16px;
  font-size: 13px;
  color: var(--text-2);
}

.binding-context > p {
  display: inline-block;
  margin: 0 0 8px;
}

.binding-context strong {
  margin-inline-start: 6px;
  color: var(--text);
}

.mapping-help {
  display: inline;
}

.mapping-help summary {
  float: right;
  cursor: pointer;
}

.mapping-help p {
  clear: both;
}

/* The one notice that sits at the foot of the body: room above it, none below. */
.will-hide {
  margin: 18px 0 0;
}

/* Saving this leaves the key on a code the app cannot see; said beside what will be sent. */
.will-unseen {
  flex: none;
  display: inline-flex;
  align-items: center;
  gap: 4px;
  margin-left: 4px;
  font-size: 12.5px;
  color: var(--accent-text);
}

.inline-link {
  margin-left: 4px;
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--accent-text);
  font: inherit;
  text-decoration: underline;
  cursor: pointer;
}
</style>
