<script setup lang="ts">
/**
 * The application profiles: the list of them on the left; the one picked on
 * the right — its name, the apps it is for, the color it is marked with, and
 * whether the keyboard switches to it by itself. What is changed here is a draft until "保存". A profile is
 * saved with the rules it already had; those are set on the home page, which
 * goes over to the saved profile so they can be set at once.
 *
 * An app can be in one enabled profile at a time. Where that would not hold,
 * the apps are offered to be moved into this profile, and taken out of the
 * other — never silently.
 */
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue'
import AppIcon from './AppIcon.vue'
import Icon from './Icon.vue'
import type { AppInfo, AppList } from '../device/types'
import { PROFILE_COLORS, type Profile, type ProfileColor } from '../device/protocol'
import { askConfirm, confirmState } from '../composables/useConfirm'
import { appNamed, listApps, pickApp } from '../stores/apps'
import { describeError, showToast } from '../stores/board'
import { closeEditor, editor, editorEntry } from '../stores/editor'
import { editingId, freeProfileColor, newChordId, ownersOf, profileColor, profiles } from '../stores/rules'

/** A profile as it is being edited: one that is saved, or one that is not yet. */
type Draft = {
  id: string | null
  name: string
  apps: string[]
  enabled: boolean
  /** What it is drawn in; a new profile starts with a color no other has. */
  color: ProfileColor
  chords: Profile['chords']
  keys: Profile['keys']
}

const COLOR_NAMES: Record<ProfileColor, string> = { blue: '蓝色', purple: '紫色', green: '绿色', orange: '橙色', teal: '青色' }

const draft = ref<Draft | null>(null)
const saving = ref(false)

/** The saved profile the draft is of; `null` while it is a new one. */
const stored = computed(() => {
  const id = draft.value?.id
  return id === null || id === undefined ? null : profiles.value.find((profile) => profile.id === id) ?? null
})

/** What is not saved yet: whether anything of the draft is worth asking about before it is dropped. */
const unsaved = computed(() => {
  const now = draft.value
  if (!now) return false
  const before = stored.value
  if (!before) return now.name.trim() !== '' || now.apps.length > 0 || now.color !== freeProfileColor(null)
  return (
    now.name !== before.name ||
    now.enabled !== before.enabled ||
    now.color !== profileColor(before) ||
    now.apps.length !== before.apps.length ||
    now.apps.some((app, at) => app !== before.apps[at])
  )
})

// ----- the list, and which profile is shown -----------------------------------

onMounted(() => {
  const target = editor.value
  const wanted = target?.kind === 'profiles' ? target : null
  const first = wanted && !wanted.create ? profiles.value.find((profile) => profile.id === wanted.select) ?? profiles.value[0] : undefined
  if (first) show(first)
  else startNew()
  void learnApps()
  watch(() => [...(draft.value?.apps ?? [])], (apps) => apps.forEach((app) => void learn(app)), { immediate: true })
})

function show(profile: Profile) {
  draft.value = { id: profile.id, name: profile.name, apps: [...profile.apps], enabled: profile.enabled, color: profileColor(profile), chords: profile.chords, keys: profile.keys }
  agreed.value = {}
}

function startNew() {
  // A new profile switches the keyboard by itself: that is what it is for.
  draft.value = { id: null, name: '', apps: [], enabled: true, color: freeProfileColor(null), chords: [], keys: [] }
  agreed.value = {}
}

/** Whether the draft may be dropped: asked of the person when it has changes. */
async function mayLeave(): Promise<boolean> {
  if (!unsaved.value) return true
  return askConfirm({
    title: '放弃未保存的修改？',
    body: '这个方案的名称、关联应用和自动启用设置还没有保存。',
    okText: '放弃',
    cancelText: '继续编辑',
    danger: true,
  })
}

async function pickProfile(profile: Profile) {
  if (draft.value?.id === profile.id || saving.value) return
  if (await mayLeave()) show(profile)
}

async function newProfile() {
  if (draft.value?.id === null || saving.value) return
  if (await mayLeave()) startNew()
}

async function cancel() {
  if (saving.value || (await mayLeave())) closeEditor()
}

// ----- the name ---------------------------------------------------------------

const nameProblem = computed(() => {
  const name = draft.value?.name.trim() ?? ''
  if (name === '') return '给方案起个名字'
  return profiles.value.some((profile) => profile.id !== draft.value?.id && profile.name === name) ? `已经有一个叫「${name}」的方案了` : ''
})

const canSave = computed(() => draft.value !== null && nameProblem.value === '')

// ----- the apps ---------------------------------------------------------------

/** What the apps a profile lists are called, and where their icons are; by bundle identifier. */
const known = reactive(new Map<string, AppInfo>())
const list = ref<AppList | null>(null)
const loading = ref(false)
const pickerOpen = ref(false)
const pickerRoot = ref<HTMLElement | null>(null)
const addButton = ref<HTMLButtonElement | null>(null)
const picker = ref<HTMLElement | null>(null)

/*
 * The list of what can be added is put at the end of the page and fixed to
 * the window: the sheet's own scrolling and its footer would cut it off. So
 * it is placed by hand — under its button, over it where there is more room
 * above, and never past an edge of the window.
 */
const PICKER_WIDTH = 272
const PICKER_HEIGHT = 324
const placement = ref<{ top?: string; bottom?: string; left: string; maxHeight: string }>({ left: '0px', maxHeight: `${PICKER_HEIGHT}px` })

function setPlacement() {
  const button = addButton.value
  if (!button) return
  const rect = button.getBoundingClientRect()
  const gap = 6
  const edge = 8
  const below = window.innerHeight - rect.bottom - gap - edge
  const over = rect.top - gap - edge
  // Over the button where all there is to add does not fit under it and there is more room above.
  const wanted = picker.value?.scrollHeight ?? PICKER_HEIGHT
  const upward = wanted > below && over > below
  const room = upward ? over : below
  placement.value = {
    top: upward ? undefined : `${rect.bottom + gap}px`,
    bottom: upward ? `${window.innerHeight - rect.top + gap}px` : undefined,
    left: `${Math.max(edge, Math.min(rect.left, window.innerWidth - PICKER_WIDTH - edge))}px`,
    // As tall as all there is to add, up to PICKER_HEIGHT; less where the window has no more.
    maxHeight: `${Math.max(96, Math.min(room, Math.max(wanted, PICKER_HEIGHT)))}px`,
  }
}

/** Apps agreed to be taken out of the profiles that have them, by profile. */
const agreed = ref<Record<string, string[]>>({})

function remember(app: AppInfo) {
  known.set(app.bundleId, app)
}

async function learnApps() {
  // The first time there is nothing to show until the answer; after that the list there is stays while it is asked again.
  const first = list.value === null
  loading.value = first
  try {
    list.value = await listApps()
    list.value.running.forEach(remember)
    // Asked again with the list open: what had the keys may be gone from it.
    if (pickerOpen.value && !picker.value?.contains(document.activeElement)) void focusFirst()
  } catch (error) {
    showToast(`读不到正在运行的应用：${describeError(error)}`, 'error')
  } finally {
    loading.value = false
  }
}

/** An app that is listed but not open: the system still knows its name. */
async function learn(bundleId: string) {
  if (known.has(bundleId)) return
  const app = await appNamed(bundleId)
  if (app) remember(app)
}

const appName = (bundleId: string) => known.get(bundleId)?.name ?? bundleId

/** What can be added: the app the person was in before this one first, then the rest. */
const candidates = computed(() => {
  const current = draft.value?.apps ?? []
  const recent = list.value?.recent
  return {
    recent: recent && !current.includes(recent.bundleId) ? recent : null,
    running: (list.value?.running ?? []).filter((app) => !current.includes(app.bundleId) && app.bundleId !== recent?.bundleId),
  }
})

function closePicker() {
  pickerOpen.value = false
  addButton.value?.focus({ preventScroll: true })
}

async function togglePicker() {
  if (pickerOpen.value) {
    closePicker()
    return
  }
  pickerOpen.value = true
  // Each time it opens: an app opened since the list was last asked for is among them then.
  await learnApps()
}

/** The keys are in the list when it opens: on the first thing to add, once the apps are in if it opened before they were. */
async function focusFirst() {
  await nextTick()
  if (!pickerOpen.value) return
  // Now that it is drawn, how much it has to show says which side of the button it goes on.
  setPlacement()
  picker.value?.querySelector<HTMLButtonElement>('.picker-item')?.focus({ preventScroll: true })
}

function onScroll(event: Event) {
  // Scrolling the list itself does not move its button.
  if (event.target instanceof Node && picker.value?.contains(event.target)) return
  setPlacement()
}

watch(pickerOpen, (open) => {
  if (open) {
    setPlacement()
    void focusFirst()
    window.addEventListener('resize', setPlacement)
    document.addEventListener('scroll', onScroll, true)
  } else {
    window.removeEventListener('resize', setPlacement)
    document.removeEventListener('scroll', onScroll, true)
  }
})
watch(loading, (now) => {
  if (!now) void focusFirst()
})

/** The keys of a menu: Esc closes it, the arrows and Home/End go through what there is to add. */
function onPickerKey(event: KeyboardEvent) {
  if (event.key === 'Escape') {
    event.stopPropagation()
    closePicker()
    return
  }
  const items = [...(picker.value?.querySelectorAll<HTMLButtonElement>('.picker-item') ?? [])]
  const at = items.indexOf(document.activeElement as HTMLButtonElement)
  const to: Record<string, number> = {
    ArrowDown: at === -1 || at === items.length - 1 ? 0 : at + 1,
    ArrowUp: at <= 0 ? items.length - 1 : at - 1,
    Home: 0,
    End: items.length - 1,
  }
  if (!(event.key in to)) return
  event.preventDefault()
  items[to[event.key]]?.focus()
}

/** The mouse went down on the list or on its button, and is not up again. */
let pressed = false

function onPickerFocusOut(event: FocusEvent) {
  // While the mouse is down on the list, the focus may leave what had it: in the app's own view of the page a press on a button takes the focus from the one that had it and gives it to nothing. That is not the person leaving the list — the click that follows is what counts. Taken for leaving, the list closed under the mouse before the click of the app pressed in it, and nothing was added.
  if (pressed) return
  const next = event.relatedTarget
  if (next instanceof Node && (picker.value?.contains(next) || addButton.value?.contains(next))) return
  pickerOpen.value = false
}

function onPointerDown(event: PointerEvent) {
  const target = event.target
  if (!(target instanceof Node)) return
  if (pickerRoot.value?.contains(target) || picker.value?.contains(target)) {
    pressed = true
    return
  }
  if (pickerOpen.value) pickerOpen.value = false
}

function onPointerUp() {
  pressed = false
}

onMounted(() => {
  document.addEventListener('pointerdown', onPointerDown)
  // Let go anywhere, the list included: over by then, wherever the pointer went.
  for (const type of ['pointerup', 'pointercancel']) document.addEventListener(type, onPointerUp, true)
})
onBeforeUnmount(() => {
  document.removeEventListener('pointerdown', onPointerDown)
  for (const type of ['pointerup', 'pointercancel']) document.removeEventListener(type, onPointerUp, true)
  window.removeEventListener('resize', setPlacement)
  document.removeEventListener('scroll', onScroll, true)
})

/** Whether the apps in `owners` may be taken from the profiles that have them; `what` names them in the question. */
async function agreeToMove(owners: Record<string, string[]>, what: string): Promise<boolean> {
  const where = Object.keys(owners).map((id) => `「${profiles.value.find((profile) => profile.id === id)?.name ?? id}」`).join('、')
  return askConfirm({
    title: '把应用移到这个方案？',
    body: `${what}已经属于启用的方案${where}。一个应用只能在一个启用的方案里；移入后，会从${where}里去掉。`,
    okText: '移入',
    cancelText: '取消',
  })
}

function rememberAgreed(owners: Record<string, string[]>) {
  for (const [id, apps] of Object.entries(owners)) agreed.value[id] = [...new Set([...(agreed.value[id] ?? []), ...apps])]
}

/** The apps of `now` that other enabled profiles have, less those already agreed to be taken. */
function toMove(now: Draft): Record<string, string[]> {
  const owners = ownersOf(now.apps, now.id)
  for (const [id, apps] of Object.entries(owners)) {
    const left = apps.filter((app) => !agreed.value[id]?.includes(app))
    if (left.length === 0) delete owners[id]
    else owners[id] = left
  }
  return owners
}

async function add(app: AppInfo) {
  const now = draft.value
  if (!now || saving.value || now.apps.includes(app.bundleId)) return
  remember(app)
  if (now.enabled) {
    const owners = ownersOf([app.bundleId], now.id)
    if (Object.values(owners).flat().length > 0 && !(await agreeToMove(owners, `「${app.name}」`))) return
    rememberAgreed(owners)
  }
  now.apps = [...now.apps, app.bundleId]
  closePicker()
}

function removeApp(bundleId: string) {
  const now = draft.value
  if (!now || saving.value) return
  now.apps = now.apps.filter((app) => app !== bundleId)
  // No longer this profile's, it is not to be taken from anywhere either.
  for (const apps of Object.values(agreed.value)) {
    const at = apps.indexOf(bundleId)
    if (at !== -1) apps.splice(at, 1)
  }
}

async function pickFromFinder() {
  const now = draft.value
  if (!now || saving.value) return
  try {
    const app = await pickApp()
    if (!app) return
    await add(app)
  } catch (error) {
    showToast(`选不了应用：${describeError(error)}`, 'error')
  }
}

async function toggle() {
  const now = draft.value
  if (!now || saving.value) return
  if (now.enabled) {
    now.enabled = false
    return
  }
  // Switched on again, the apps it lists have to be its alone among the enabled profiles.
  const owners = toMove(now)
  if (Object.keys(owners).length > 0 && !(await agreeToMove(owners, '这个方案里的一些应用'))) return
  rememberAgreed(owners)
  now.enabled = true
}

// ----- save and delete ----------------------------------------------------------

async function save() {
  const now = draft.value
  if (!now || saving.value || nameProblem.value !== '') return
  const take: Record<string, string[]> = {}
  if (now.enabled) {
    const owners = toMove(now)
    if (Object.keys(owners).length > 0 && !(await agreeToMove(owners, '这个方案里的一些应用'))) return
    Object.assign(take, agreed.value, owners)
  }
  saving.value = true
  try {
    const profile: Profile = {
      id: now.id ?? newChordId(),
      name: now.name.trim(),
      apps: [...new Set(now.apps)],
      enabled: now.enabled,
      color: now.color,
      chords: now.chords,
      keys: now.keys,
    }
    // The home page edits it from now on, so its keys can be set at once.
    if (await editorEntry({ kind: 'save-profile', profile, take, select: true })) closeEditor()
  } finally {
    saving.value = false
  }
}

async function remove() {
  const before = stored.value
  if (!before || saving.value) return
  const ok = await askConfirm({
    title: `删除「${before.name}」？`,
    body: '这个方案的专属键位和组合键会一并删除，它关联的应用改用默认方案。',
    okText: '删除',
    cancelText: '取消',
    danger: true,
  })
  if (!ok) return
  saving.value = true
  try {
    if (await editorEntry({ kind: 'delete-profile', id: before.id })) {
      const next = profiles.value[0]
      if (next) show(next)
      else draft.value = null
    }
  } finally {
    saving.value = false
  }
}
</script>

<template>
  <header class="sheet-head">
    <h2>应用方案</h2>
    <button class="btn btn-primary add" type="button" :disabled="saving" @click="newProfile"><Icon name="plus" :size="16" />新建方案</button>
    <button class="icon-btn" aria-label="关闭" type="button" :disabled="saving" @click="cancel"><Icon name="close" /></button>
  </header>

  <div class="profiles">
    <nav class="profile-list" aria-label="方案">
      <!-- The tick marks the one the home page is editing. -->
      <button
        v-for="profile in profiles"
        :key="profile.id"
        type="button"
        class="profile-item"
        :class="{ 'is-selected': draft?.id === profile.id }"
        :aria-current="draft?.id === profile.id"
        @click="pickProfile(profile)"
      >
        <span class="tick" :class="{ on: editingId === profile.id }" aria-hidden="true">✓</span>
        <i class="profile-dot" :class="`profile-${profileColor(profile)}`" aria-hidden="true" />
        <span class="profile-item-name">{{ profile.name }}</span>
        <span v-if="!profile.enabled" class="profile-item-off" title="自动启用已关闭：键盘不切换到这个方案">未启用</span>
      </button>
      <button v-if="draft?.id === null" type="button" class="profile-item is-selected is-new" aria-current="true">
        <span class="tick" aria-hidden="true">✓</span><span class="profile-item-name">新方案</span>
      </button>
      <p v-if="profiles.length === 0 && draft?.id !== null" class="profile-empty">还没有应用方案</p>
    </nav>

    <section v-if="draft" class="profile-detail">
      <div class="field">
        <label class="field-label" for="profile-name">方案名称</label>
        <input
          id="profile-name"
          v-model="draft.name"
          class="field-input"
          type="text"
          maxlength="30"
          placeholder="比如：浏览器"
          spellcheck="false"
          autocomplete="off"
          @keydown.enter="save"
        />
        <p v-if="draft.name.trim() !== '' && nameProblem" class="field-problem" role="alert">{{ nameProblem }}</p>
      </div>

      <div class="field">
        <span class="field-label">关联应用<span class="field-note">切到这些应用时，键盘就用这个方案的键位</span></span>
        <div class="apps">
          <span v-for="bundleId in draft.apps" :key="bundleId" class="app-chip">
            <AppIcon :app="known.get(bundleId) ?? null" :bundle-id="bundleId" />
            <span class="app-name">{{ appName(bundleId) }}</span>
            <button type="button" class="chip-remove" :aria-label="`移除 ${appName(bundleId)}`" :disabled="saving" @click="removeApp(bundleId)">
              <Icon name="close" :size="13" />
            </button>
          </span>
          <div ref="pickerRoot" class="app-picker">
            <button ref="addButton" type="button" class="btn add-app" :disabled="saving" aria-haspopup="menu" :aria-expanded="pickerOpen" @click="togglePicker">
              <Icon name="plus" :size="16" />添加应用
            </button>
          </div>
          <Teleport to="body">
            <div
              v-if="pickerOpen"
              ref="picker"
              class="picker popup"
              role="menu"
              aria-label="添加应用"
              :style="placement"
              :inert="confirmState.open"
              @keydown="onPickerKey"
              @focusout="onPickerFocusOut"
            >
              <p v-if="loading" class="picker-heading">正在查看打开了哪些应用…</p>
              <p v-else-if="!candidates.recent && candidates.running.length === 0" class="picker-heading">没有别的应用可以添加</p>
              <template v-if="candidates.recent">
                <p class="picker-heading">打开本应用前使用的</p>
                <button type="button" class="picker-item" role="menuitem" @click="add(candidates.recent)">
                  <AppIcon :app="candidates.recent" :bundle-id="candidates.recent.bundleId" />
                  <span class="picker-name">{{ candidates.recent.name }}</span>
                </button>
              </template>
              <template v-if="candidates.running.length > 0">
                <p class="picker-heading">正在运行的</p>
                <button v-for="app in candidates.running" :key="app.bundleId" type="button" class="picker-item" role="menuitem" @click="add(app)">
                  <AppIcon :app="app" :bundle-id="app.bundleId" />
                  <span class="picker-name">{{ app.name }}</span>
                </button>
              </template>
              <hr />
              <button type="button" class="picker-item" role="menuitem" @click="pickFromFinder">
                <span class="app-icon is-placeholder" aria-hidden="true"><Icon name="folder" :size="13" /></span>
                <span class="picker-name">从访达选择…</span>
              </button>
            </div>
          </Teleport>
        </div>
      </div>

      <div class="field">
        <span class="field-label">颜色<span class="field-note">首页的选择器、键盘外沿和编辑窗口顶上，都用它标出这个方案</span></span>
        <div class="swatches" role="radiogroup" aria-label="方案颜色">
          <button
            v-for="color in PROFILE_COLORS"
            :key="color"
            type="button"
            class="swatch"
            :class="[`profile-${color}`, { 'is-picked': draft.color === color }]"
            role="radio"
            :aria-checked="draft.color === color"
            :aria-label="COLOR_NAMES[color]"
            :title="COLOR_NAMES[color]"
            :disabled="saving"
            @click="draft.color = color"
          >
            <span aria-hidden="true">✓</span>
          </button>
        </div>
      </div>

      <div class="field">
        <div class="switch-row">
          <span>
            <span class="field-label">自动启用</span>
            <span class="field-note">{{
              draft.enabled ? '切到关联的应用时，键盘自动改用这个方案的键位。' : '已关闭：键盘不切换到这个方案；它在这里和首页仍可查看和编辑。'
            }}</span>
          </span>
          <button type="button" class="switch" role="switch" :aria-checked="draft.enabled" aria-label="自动启用" :disabled="saving" @click="toggle">
            <span />
          </button>
        </div>
      </div>
    </section>

    <section v-else class="profile-none">
      <h3>把键位按应用分开</h3>
      <p>新建一个方案，关联几个应用，再为它单独改键。</p>
      <p>切到这些应用时，键盘就用这个方案的键位；其他时候用默认键位。</p>
      <button class="btn btn-primary" type="button" @click="startNew"><Icon name="plus" :size="16" />新建方案</button>
    </section>
  </div>

  <footer v-if="draft" class="sheet-foot">
    <button v-if="stored" class="sheet-link is-danger" type="button" :disabled="saving" @click="remove">删除方案</button>
    <span class="spacer" />
    <button class="btn" type="button" :disabled="saving" @click="cancel">取消</button>
    <button class="btn btn-primary" type="button" :disabled="saving || !canSave" @click="save">保存</button>
  </footer>
</template>

<style scoped>
.profiles {
  flex: 1;
  min-height: 0;
  display: grid;
  grid-template-columns: 184px minmax(0, 1fr);
}

/* ----- the list ----- */

.profile-list {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 12px 8px;
  overflow-y: auto;
  border-right: 1px solid var(--border);
}

.profile-item {
  display: flex;
  align-items: center;
  gap: 4px;
  min-height: 32px;
  padding: 0 10px;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--text);
  text-align: left;
  font-size: 13px;
}

.profile-item:hover:not(.is-selected) {
  background: var(--surface-2);
}

.profile-item.is-selected {
  background: var(--surface);
  box-shadow: var(--shadow-card), inset 0 0 0 1px var(--border);
  font-weight: 500;
}

.profile-item.is-new .profile-item-name {
  color: var(--text-2);
}

.tick {
  flex: none;
  width: 14px;
  color: var(--accent-text);
  font-weight: 700;
  visibility: hidden;
}

.tick.on {
  visibility: visible;
}

.profile-item-name {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}

.profile-item-off {
  flex: none;
  color: var(--text-3);
  font-size: 10.5px;
}

.profile-empty {
  margin: 4px 10px;
  color: var(--text-3);
  font-size: 12px;
}

/* ----- the profile ----- */

.profile-detail {
  overflow-y: auto;
  padding: 20px 24px;
}

.field {
  margin-bottom: 22px;
}

.field-label {
  display: block;
  margin-bottom: 8px;
  font-size: 13px;
  font-weight: 600;
}

.field-note {
  display: block;
  margin-top: 2px;
  color: var(--text-2);
  font-size: 12px;
  font-weight: 400;
}

.field-input {
  width: 100%;
  max-width: 420px;
  height: 34px;
  padding: 0 10px;
  border: 1px solid var(--border-strong);
  border-radius: 9px;
  background: var(--surface);
  color: var(--text);
  font: inherit;
  font-size: 14px;
}

.field-input::placeholder {
  color: var(--text-3);
}

.field-input:focus {
  outline: 2px solid var(--accent);
  outline-offset: -1px;
}

.field-problem {
  margin: 6px 0 0;
  color: var(--danger);
  font-size: 12px;
}

/* The apps, each as a chip with its icon; then the way to add one. */
.apps {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
}

.app-chip {
  display: inline-flex;
  align-items: center;
  gap: 7px;
  max-width: 100%;
  height: 32px;
  padding: 0 6px 0 7px;
  border: 1px solid var(--border-strong);
  border-radius: 9px;
  background: var(--surface);
  font-size: 13px;
}

.app-name {
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}

.chip-remove {
  display: grid;
  place-items: center;
  flex: none;
  width: 18px;
  height: 18px;
  padding: 0;
  border: 0;
  border-radius: 50%;
  background: transparent;
  color: var(--text-2);
}

.chip-remove:hover:not(:disabled) {
  background: var(--surface-3);
  color: var(--text);
}

.app-picker {
  position: relative;
}

.add-app {
  height: 32px;
  padding: 0 12px;
  color: var(--accent-text);
  border-color: transparent;
  background: transparent;
}

.add-app:hover:not(:disabled),
.add-app[aria-expanded='true'] {
  background: var(--accent-soft);
}

/* What there is to add, fixed to the window by `setPlacement`; over the sheet, under the dialogs. */
.picker {
  position: fixed;
  z-index: 45;
  width: 272px;
  overflow-y: auto;
  padding: 6px;
  border: 1px solid var(--border);
  border-radius: 10px;
  box-shadow: var(--shadow-float);
}

.picker-heading {
  margin: 6px 8px 4px;
  color: var(--text-3);
  font-size: 11px;
}

.picker hr {
  margin: 6px 4px;
  border: 0;
  border-top: 1px solid var(--border);
}

.picker-item {
  display: flex;
  align-items: center;
  gap: 9px;
  width: 100%;
  min-height: 32px;
  padding: 4px 8px;
  border: 0;
  border-radius: 7px;
  background: transparent;
  color: var(--text);
  text-align: left;
  font-size: 13px;
}

.picker-item:hover,
.picker-item:focus-visible {
  background: var(--surface-2);
  outline: none;
}

.picker-name {
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}

/* The Finder's own tile, where an app's icon goes. */
.picker-item .is-placeholder {
  display: grid;
  place-items: center;
  width: 22px;
  height: 22px;
  border-radius: 5.5px;
  background: linear-gradient(180deg, var(--surface-3), var(--border-strong));
  color: var(--text);
}

/* ----- the color ----- */

/* One button per color: a ring in it, and the one picked ringed once more. */
.swatches {
  display: flex;
  gap: 10px;
}

.swatch {
  display: grid;
  place-items: center;
  width: 26px;
  height: 26px;
  padding: 0;
  border: 2px solid transparent;
  border-radius: 50%;
  background: var(--profile-color);
  /* The tick is in the color of what is behind, so it reads on a light color and a dark one. */
  box-shadow: inset 0 0 0 2px var(--drawer-bg);
  color: var(--drawer-bg);
  font-size: 11px;
  font-weight: 700;
  line-height: 1;
  transition: border-color 0.12s;
}

.swatch:hover:not(:disabled) {
  border-color: var(--profile-line);
}

.swatch.is-picked,
.swatch.is-picked:hover:not(:disabled) {
  border-color: var(--profile-color);
}

.swatch > span {
  visibility: hidden;
}

.swatch.is-picked > span {
  visibility: visible;
}

/* ----- the switch ----- */

.switch-row {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
}

.switch-row .field-label {
  margin-bottom: 0;
}

.switch {
  position: relative;
  flex: none;
  width: 38px;
  height: 22px;
  padding: 0;
  border: 0;
  border-radius: 11px;
  background: var(--border-strong);
  transition: background 0.15s;
}

.switch span {
  position: absolute;
  top: 2px;
  left: 2px;
  width: 18px;
  height: 18px;
  border-radius: 50%;
  background: #fff;
  box-shadow: 0 1px 2px rgb(0 0 0 / 25%);
  transition: left 0.15s;
}

.switch[aria-checked='true'] {
  background: var(--ok);
}

.switch[aria-checked='true'] span {
  left: 18px;
}

.switch:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

/* ----- nothing to show yet ----- */

.profile-none {
  display: grid;
  align-content: center;
  justify-items: center;
  gap: 4px;
  padding: 24px;
  color: var(--text-2);
  text-align: center;
  font-size: 13px;
}

.profile-none h3 {
  margin-bottom: 4px;
  color: var(--text);
  font-size: 16px;
}

.profile-none .btn {
  margin-top: 14px;
}

.add {
  flex: none;
}

.spacer {
  flex: 1;
}

.sheet-link.is-danger {
  color: var(--danger);
}
</style>
