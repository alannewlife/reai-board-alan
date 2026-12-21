<script setup lang="ts">
import { computed, onBeforeUnmount, reactive, ref, watch } from 'vue'
import ModeScope from './ModeScope.vue'
import ProfileBadge from './ProfileBadge.vue'
import type { BoardMode } from '../device/types'
import Icon from './Icon.vue'
import KeycapRow from './KeycapRow.vue'
import SelectionHint from './SelectionHint.vue'
import MediaPicker from './MediaPicker.vue'
import ScrollPicker from './ScrollPicker.vue'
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
  canScopeKey,
  describeKey,
  factoryDefaults,
  isFactoryKey,
  isOff,
  makeShortcut,
  mediaAction,
  scrollAction,
  shortcutAction,
  shortcutIsComplete,
  splitShortcut,
  turnDirection,
  visibleToApp,
  type AppAction,
  type KeyBinding,
  type ScrollDirection,
  type ScrollSpeed,
  type ScrollTarget,
} from '../device/protocol'
import { board } from '../stores/board'
import { closeEditor, editorEntry, editorProfile, editorProfileId, editorProfileName } from '../stores/editor'
import { appKeys, chords, editingId, hasDifferentKeyActions, keyRuleFor, keysFor, ownKeyRules } from '../stores/rules'

type Tab = 'shortcut' | 'media' | 'selection' | 'scroll'

const draft = reactive({
  tab: 'shortcut' as Tab,
  holdSelection: false,
  mods: 0,
  usage: null as number | null,
  mediaValue: null as number | null,
  scrollDirection: 'down' as ScrollDirection,
  scrollTarget: 'window' as ScrollTarget,
  scrollSpeed: 'normal' as ScrollSpeed,
})

const props = defineProps<{ index: number }>()
const keyDef = computed(() => KEY_DEFS[props.index])
const saving = ref(false)
const scope = ref<BoardMode | null>(null)
const scoped = computed(() => canScopeKey(props.index))
const editingAllModes = computed(() => scoped.value && scope.value === null)
const mixedModes = computed(() => editingAllModes.value && hasDifferentKeyActions(props.index))
const selectedKeys = computed(() => keysFor(scope.value))
watch(() => props.index, index => { scope.value = canScopeKey(index) ? board.mode : null }, { immediate: true })
let active = true
onBeforeUnmount(() => { active = false })

const binding = computed(() => board.bindings[props.index] ?? (scoped.value ? factoryDefaults()[props.index] : undefined))
const current = computed(() => mixedModes.value ? null : describeKey(props.index, binding.value, selectedKeys.value))

/** Whether the editor saves to an application profile; `null` there is the default rules. */
const inProfile = computed(() => editorProfileId.value !== null)
const profileName = computed(() => editorProfileName.value ?? '')
const factoryNow = computed(() => isFactoryKey(props.index, binding.value, selectedKeys.value))
const currentState = computed(() => {
  if (mixedModes.value) return '各档设置不同'
  const info = current.value
  if (!info || info.title === '—') return '尚未读取'
  if (!info.bound) return '无功能'
  if (keyRuleFor(props.index, scope.value)?.inherited === false) return '方案专属功能'
  // In a profile, what is not its own is taken from the default rules, as those are.
  if (inProfile.value) return factoryNow.value ? '继承默认 · 出厂功能' : '继承默认 · 已改'
  return factoryNow.value ? '出厂功能' : '自定义功能'
})

/** Whether a chord holds this key down while its trigger is pressed: one live where the dial is, or in the position being edited. */
const heldInChord = computed(() => {
  const def = keyDef.value
  return def !== null && chords.all.some(rule => !isOff(rule.action) && rule.held.includes(def.index) && (!scope.value || rule.mode === scope.value))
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
  if (action.kind === 'scroll') return '滚轮事件由本应用在电脑上发出，不碰鼠标也不抢焦点'
  if (heldInChord.value) return '它要被按住去组组合键，自己的动作得等松手才发，按住它也不会一直按着'
  return '这样 USB 和蓝牙下都能用'
})

/** The CHAT position of the dial: never pressed, so there is nothing for the app to answer. */
const keyboardOnly = computed(() => keyDef.value !== null && !canAppPress(keyDef.value.index))

/** What "保存" says it saves to: read at the last step, it says once more whose settings these are. */
const saveTitle = computed(() => (keyboardOnly.value ? '保存到键盘（所有方案共用）' : `保存到${editorProfile.value?.name ?? '默认方案'}`))

function seedFromAction(action: AppAction) {
  if (action.kind === 'shortcut') {
    draft.tab = 'shortcut'
    draft.mods = action.mods
    // No main key — the `fn` key on its own — is kept here as "none picked".
    draft.usage = action.usage || null
  } else if (action.kind === 'toggle_selection' || action.kind === 'hold_selection') {
    draft.holdSelection = action.kind === 'hold_selection'
    draft.tab = 'selection'
  } else if (action.kind === 'scroll') {
    draft.scrollDirection = action.direction
    draft.scrollTarget = action.target
    draft.scrollSpeed = action.speed
    draft.tab = 'scroll'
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
    draft.tab = 'shortcut'
    draft.mods = 0
    draft.usage = null
    draft.holdSelection = false
    draft.mediaValue = null
    draft.scrollTarget = 'window'
    draft.scrollSpeed = 'normal'
    draft.scrollDirection = turnDirection(index)
    if (mixedModes.value) return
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
  // A scroll is whole as it stands: every choice has one made.
  if (draft.tab === 'scroll') return true
  return draft.tab === 'shortcut' ? shortcutIsComplete(draft.mods, draft.usage) : draft.mediaValue !== null
})

/**
 * A turn of the knob reads on the way it is turned — left up the page, right
 * down it — so that is where a scroll starts out, whenever the scroll is
 * taken up afresh for this key.
 */
function pickTab(tab: Tab) {
  if (tab === 'scroll' && draft.tab !== 'scroll' && keyRuleFor(props.index, scope.value)?.action.kind !== 'scroll') {
    draft.scrollDirection = turnDirection(props.index)
  }
  draft.tab = tab
}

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
  return def === null ? [] : chords.all.filter((rule) => !isOff(rule.action) && (rule.held.includes(def.index) || rule.trigger === def.index))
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
const hasSelectedMapping = computed(() => editingAllModes.value
  ? appKeys.all.some(rule => rule.index === props.index)
  : keyRuleFor(props.index, scope.value) !== undefined)

/**
 * What the profile being edited sets for this key itself, in the positions
 * being edited. That, and only that, is what "恢复继承" takes away.
 */
const ownMapping = computed(() => ownKeyRules(props.index, scope.value).length > 0)

/** "恢复出厂" is only waiting for the keyboard then; nothing more to ask for. */
const restorePending = computed(() => keyDef.value !== null && appKeys.pending.includes(keyDef.value.index))
const canRestoreFactory = computed(() => hasSelectedMapping.value || (
  !restorePending.value && !isFactoryKey(props.index, binding.value, [])
))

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
  if (draft.tab === 'scroll') return scrollAction(draft.scrollDirection, draft.scrollTarget, draft.scrollSpeed)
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
  if (byApp.value) void commit({ kind: 'save-app-key', index, mode: scope.value, action: draftAction(), profile: editorProfileId.value })
  else void commit({ kind: 'save-board-key', index, binding: draftBinding() })
}

function disable() {
  void commit({ kind: 'disable-key', mode: scope.value, index: props.index, profile: editorProfileId.value })
}

function restoreKey() {
  const profile = editorProfileId.value
  // In a profile there is nothing of the keyboard's to put back: the key goes back to following the default rules.
  if (profile === null) void commit({ kind: 'restore-key', mode: scope.value, index: props.index })
  else void commit({ kind: 'restore-inherited', mode: scope.value, index: props.index, profile })
}

function tryIt() {
  if (canSave.value) void editorEntry({ kind: 'test-key', action: draftAction() })
}
</script>

<template>
  <header class="sheet-head">
    <h2>
      <span class="title">{{ keyDef.name }} <span>按键设置</span></span>
      <!-- Whose settings these are, in the profile's color as on the home page; the header never scrolls away. -->
      <ProfileBadge :profile="editorProfile" :note="keyboardOnly ? '所有方案共用' : '默认方案'" />
    </h2>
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
        @click="pickTab('selection')"
      >
        选择
      </button>
      <button
        v-if="byApp"
        class="sheet-segment-btn"
        :class="{ active: draft.tab === 'scroll' }"
        :aria-pressed="draft.tab === 'scroll'"
        type="button"
        @click="pickTab('scroll')"
      >
        滚动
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
      <p v-else-if="current && unseenNow" class="sheet-notice">
        本应用现在看不到这个键：它被改成了“{{ current?.title }}”，不是出厂设置。首页上按它不会亮，组合键里也用不了。{{
          keyboardOnly ? '点“恢复出厂”，它就回来了。' : '重新保存一次这个键，或点“恢复出厂”，它就回来了。'
        }}
      </p>

      <ModeScope v-if="scoped" :modes="scope ? [scope] : null" @pick="scope = $event" />
      <p v-if="editingAllModes" class="sheet-hint">保存、设为无功能和恢复出厂都会同时应用到三个档位。</p>
      <div class="binding-context">
        <p>
          当前功能 <strong>{{ currentState }}</strong><template v-if="current?.bound"> · {{ current.title }}</template>
        </p>
        <details class="mapping-help">
          <summary>工作原理</summary>
          <p v-if="keyboardOnly" class="sheet-hint">CHAT 档只能由键盘自身发送，无法使用 fn。{{ editingId ? '它保存在键盘上，所有方案共用。' : '' }}</p>
          <p v-else class="sheet-hint">由本应用在电脑上按出来（{{ whyApp }}）。键盘上的这个键保持出厂设置。</p>
          <p v-if="followsTheKey" class="sheet-hint">{{
            draft.tab === 'scroll'
              ? canHold(index) ? '每按一下滚动一格；按住不放会一直滚动，松开即停。' : '每转一格滚动一次。'
              : '电脑上的键跟随实体按键一起按下和松开。'
          }}</p>
          <template v-if="inProfile">
            <p class="sheet-hint">方案专属的设置只对「{{ profileName }}」生效。继承的设置跟随默认方案：默认方案里改了，这里也跟着变。</p>
            <p class="sheet-hint">保存：改过的设置成为这个方案的专属设置。</p>
            <p class="sheet-hint">设为无功能：在「{{ profileName }}」里单按这个键时不触发动作，默认方案的动作也不会触发。</p>
            <p class="sheet-hint">恢复继承：去掉这个方案对它的专属设置，回到跟随默认方案。</p>
          </template>
          <template v-else>
            <p class="sheet-hint">设为无功能：单按这个键时不触发动作。</p>
            <p class="sheet-hint">恢复出厂：把所选档位改回键盘原本的功能。</p>
          </template>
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
      <ScrollPicker
        v-else-if="draft.tab === 'scroll'"
        v-model:direction="draft.scrollDirection"
        v-model:target="draft.scrollTarget"
        v-model:speed="draft.scrollSpeed"
      />
      <section v-else class="sheet-group">
        <h3 class="sheet-group-label">标准多媒体</h3>
        <MediaPicker :selected="draft.mediaValue" :hint="keyboardOnly ? '由键盘直接发送。再次点击已选的动作可取消选择。' : undefined" @pick="pickMedia" />
      </section>

      <!-- Read right before "保存": what saving would cost. -->
      <p v-if="hidesKey" class="sheet-notice will-hide">{{ UNSEEN_BY_SAVING }}</p>
    </div>
  </div>

  <footer class="sheet-foot">
    <button class="btn btn-primary" :disabled="!canSave || board.busy || saving" type="button" :title="saveTitle" @click="save">
      <template v-if="keyboardOnly">保存到键盘（所有方案共用）</template>
      <template v-else>保存到<span class="save-target">{{ editorProfile?.name ?? '默认方案' }}</span></template>
    </button>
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
      <span class="will-send-label">{{ draft.tab === 'scroll' ? '将执行' : byApp ? '将按出' : '将发送' }}</span>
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
      :title="inProfile
        ? `只在「${profileName}」里不触发动作；默认方案的动作也不触发`
        : (editingAllModes ? '三个档位单按这个键时都不执行动作' : '在所选范围单按这个键时不执行动作')"
      @click="disable"
    >
      设为无功能
    </button>
    <button
      v-if="inProfile"
      class="sheet-link"
      :disabled="board.busy || saving || !ownMapping"
      type="button"
      :title="ownMapping ? '去掉这个方案的专属设置，回到跟随默认方案' : '这个键没有专属设置，已经在沿用默认方案'"
      @click="restoreKey"
    >
      恢复继承
    </button>
    <button
      v-else
      class="sheet-link"
      :disabled="board.busy || saving || !canRestoreFactory"
      type="button"
      :title="restorePending && !canRestoreFactory ? '连上键盘后自动改回' : (editingAllModes ? '三个档位都恢复出厂功能' : '将这个键恢复出厂功能')"
      @click="restoreKey"
    >
      恢复出厂
    </button>
    <button class="sheet-link" :disabled="saving" type="button" @click="closeEditor">取消</button>
  </footer>
</template>

<style scoped>
/* The key's name, then whose settings these are, side by side. */
.sheet-head h2 {
  display: flex;
  align-items: center;
  gap: 10px;
}

/* The key's name keeps its width; a long profile name is what gives. */
.sheet-head h2 .title {
  flex: none;
}

/* "按键设置", after the key's name. */
.sheet-head h2 .title > span {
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
