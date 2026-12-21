<script setup lang="ts">
import { computed, nextTick, ref } from 'vue'
import ChordEditor from './ChordEditor.vue'
import Icon from './Icon.vue'
import KeycapRow from './KeycapRow.vue'
import ProfileBadge from './ProfileBadge.vue'
import { CHORD_MODES, describeAction, isOff, keyName, modeClass, type AppAction } from '../device/protocol'
import type { BoardMode } from '../device/types'
import { board } from '../stores/board'
import { closeEditor, editorEntry } from '../stores/editor'
import { chordCount, chords, editingProfile, liveChord, matchesMode } from '../stores/rules'

const selection = ref<string | null>()
const filter = ref<BoardMode | null>(null)
const notice = ref('')
const list = ref<HTMLElement | null>(null)
// "全部" is the three positions together: what it counts is the sum of theirs.
const filters = computed(() => [null, ...CHORD_MODES].map(mode => ({
  mode, count: chordCount(mode),
})))
/** One row for each chord in each dial position, in the dial's order. */
const rows = computed(() =>
  chords.all
    .filter(rule => matchesMode(rule, filter.value))
    .sort((a, b) => CHORD_MODES.indexOf(a.mode) - CHORD_MODES.indexOf(b.mode)),
)

function filterBy(mode: BoardMode | null) {
  filter.value = mode
  notice.value = ''
  if (list.value) list.value.scrollTop = 0
}

function back(message = '') {
  selection.value = undefined
  notice.value = message
}

defineExpose({ editing: computed(() => selection.value !== undefined), back })

/**
 * Back from the chord editor. A chord saved for other positions than the list
 * is showing brings the whole list back; one left out of a position in this
 * profile says so, as that is a change of its own.
 */
async function saved(modes: BoardMode[], switchedOff: boolean) {
  if (filter.value && !modes.includes(filter.value)) filterBy(null)
  back(switchedOff ? '已保存组合键；没勾选的档位已在这个方案里关掉' : '已保存组合键')
  await nextTick()
  const row = list.value?.querySelector<HTMLElement>(modes.map(mode => `[data-mode="${mode}"]`).join(', '))
  row?.scrollIntoView({ block: 'nearest' })
}

const directions: Record<number, string> = { 79: '右', 80: '左', 81: '下', 82: '上' }
function purpose(action: AppAction) {
  if (action.kind !== 'shortcut') return describeAction(action)
  const direction = directions[action.usage]
  if (!direction || (action.mods & ~0x22)) return ''
  return '向' + direction + (action.mods ? '选择' : '移动')
}
</script>

<template>
  <div v-show="selection === undefined" class="overview">
    <header class="sheet-head">
      <h2>
        组合键
        <!-- Whose chords these are, in the profile's color as on the home page. -->
        <ProfileBadge :profile="editingProfile" note="默认方案" />
      </h2>
      <span class="notice" role="status" :title="editingProfile ? '「继承」的组合跟随默认方案，「专属」的只属于这个方案，「已关掉」的在这里不生效' : undefined">{{ liveChord || notice }}</span>
      <button class="btn btn-primary add" type="button" @click="selection = null"><Icon name="plus" :size="16" />添加组合键</button>
      <button class="icon-btn" aria-label="关闭" type="button" @click="closeEditor"><Icon name="close" /></button>
    </header>
    <div v-if="board.access === false" class="access">运行组合键需要「辅助功能」权限
      <button class="inline-link" type="button" @click="editorEntry({ kind: 'request-access' })">去授权</button>
    </div>
    <div class="filters" role="group" aria-label="按档位筛选组合键">
      <button v-for="item in filters" :key="item.mode ?? 'all'" type="button" :class="item.mode ? modeClass(item.mode) : ''"
        :aria-pressed="filter === item.mode" @click="filterBy(item.mode)">
        <i v-if="item.mode" class="mode-dot" />{{ item.mode ?? '全部' }} <span>{{ item.count }}</span>
      </button>
      <span v-if="board.mode" class="current" :class="modeClass(board.mode)">当前拨杆 <i class="mode-dot" />{{ board.mode }}</span>
    </div>
    <div class="columns headings"><span>档位</span><span class="held">按住</span><span>再按或转动</span><span>执行动作</span></div>
    <div ref="list" class="list">
      <button v-for="rule in rows" :key="rule.id" class="columns rule-row" :class="{ 'is-off': isOff(rule.action) }" type="button"
        :data-rule="rule.id" :data-mode="rule.mode" @click="selection = rule.id">
        <span class="scope" :class="modeClass(rule.mode)">
          <span><i class="mode-dot" />{{ rule.mode }}</span>
          <!-- In a profile: taken from the default rules, the profile's own, or switched off here. -->
          <em v-if="editingProfile" class="source" :class="{ 'is-own': rule.inherited === false }">{{ isOff(rule.action) ? '已关掉' : rule.inherited === false ? '专属' : '继承' }}</em>
        </span>
        <KeycapRow class="held" :labels="rule.held.map(keyName)" />
        <span class="trigger"><Icon v-if="rule.trigger < 2" :name="rule.trigger ? 'cw' : 'ccw'" :size="15" />{{ keyName(rule.trigger) }}</span>
        <span class="result">
          <strong v-if="isOff(rule.action)">不生效</strong>
          <template v-else>
            <strong>{{ purpose(rule.action) }}</strong><span v-if="rule.action.kind === 'shortcut'">{{ describeAction(rule.action) }}</span>
          </template>
        </span>
        <Icon class="open" name="chevron" :size="16" />
      </button>
      <p v-if="!rows.length" class="empty">{{ filter ?? '全部' }} 暂无组合键，点击上方「添加组合键」新建。</p>
    </div>
  </div>
  <div v-if="selection !== undefined" class="detail">
    <ChordEditor :id="selection" @saved="saved" @removed="back" @cancel="back()" />
  </div>
</template>

<style scoped>
.overview, .detail { display: flex; flex-direction: column; min-height: 0; flex: 1; }
.detail { container-type: inline-size; }
.detail :deep(.sheet-head h2) { font-size: 17px; }
/* The sheet's name, then whose chords these are, side by side. */
.overview .sheet-head h2 { display: flex; align-items: center; gap: 10px; }
.notice, .current, .access { font-size: 12px; color: var(--text-2); }
.notice { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.access { padding: 8px 26px; background: var(--accent-soft); }
.add, .trigger, .result { display: flex; align-items: center; gap: 7px; }
.filters { display: flex; gap: 6px; padding: 14px 24px; align-items: center; }
.filters button {
  display: flex; align-items: center; height: 32px; padding-inline: 12px; gap: 2px;
  border-radius: 9px; font-size: 13px; font-weight: 600; color: var(--text-2);
  border: 1px solid var(--border); background: var(--surface);
}
.filters button:hover { border-color: var(--border-strong); }
.filters button[aria-pressed=true] {
  color: var(--mode-text, var(--text));
  border-color: var(--mode-color, var(--text-2));
  background: color-mix(in srgb, var(--mode-color, var(--text)) 10%, var(--surface));
}
.filters button span { font-weight: 400; margin-left: 5px; font-variant-numeric: tabular-nums; }
.current { margin-left: auto; }
.current i { margin-left: 6px; }
/*
 * A row reads: in this position, hold these, then press that — and this
 * happens. By proximity, what is held stands right against what is pressed
 * after it, the two of them being the trigger; the action stands well apart
 * from both, as what the trigger brings about. The columns take what their
 * longest content takes and no more, so that what is left of the row — up to
 * a point, past which the action's column has it — is the space between the
 * trigger and the action. The scope is a condition of its own, at the far left.
 */
.columns {
  display: grid;
  grid-template-columns:
    84px /* the scope */
    144px /* what is held: the widest two keys */
    84px /* what is pressed after: the longest name */
    minmax(8px, 119px) /* the space that sets the action apart */
    minmax(140px, 1fr) /* the action */
    18px; /* the chevron */
  column-gap: 14px;
  align-items: center;
  padding: 0 16px;
}
/* What is held ends where what comes next begins, be it one key or two. */
.held { justify-self: end; }
/* Past the space that sets the action apart. */
.result, .headings > :last-child { grid-column: 5; }
.headings { margin: 0 20px; height: 32px; flex: none; font-size: 12px; color: var(--text-2); }
.list { margin: 0 20px 18px; overflow-y: auto; border: 1px solid var(--border); background: var(--surface); border-radius: 12px; }
.rule-row { width: 100%; min-height: 46px; text-align: left; color: var(--text); font-size: 13px; }
.rule-row + .rule-row { border-top: 1px solid var(--border); }
.rule-row:hover, .rule-row:focus-visible { background: var(--surface-2); }
/* Switched off in this profile: the keys are there, but nothing comes of them. */
.rule-row.is-off { opacity: 0.55; }
.rule-row.is-off .result strong { color: var(--text-3); font-weight: 500; }
.scope { display: grid; gap: 1px; color: var(--mode-text, var(--text-2)); font-size: 12px; font-weight: 600; }
.source { font-style: normal; font-size: 10px; font-weight: 500; color: var(--text-3); }
.source.is-own { color: var(--own-text); }
.result { flex-wrap: wrap; gap: 3px 10px; padding-block: 5px; }
.result strong { font-weight: 550; }
.result strong:empty { display: none; }
.result span { color: var(--text-2); font-size: 14px; }
.open { grid-column: 6; color: var(--text-3); }
.empty { text-align: center; padding: 42px 12px; font-size: 14px; color: var(--text-2); }
</style>
