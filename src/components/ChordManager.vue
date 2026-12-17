<script setup lang="ts">
import { computed, nextTick, ref } from 'vue'
import ChordEditor from './ChordEditor.vue'
import Icon from './Icon.vue'
import KeycapRow from './KeycapRow.vue'
import { CHORD_MODES, describeAction, keyName, modeClass, type AppAction } from '../device/protocol'
import type { BoardMode } from '../device/types'
import { board } from '../stores/board'
import { closeEditor, editorEntry } from '../stores/editor'
import { chordCount, chords, liveChord, matchesMode } from '../stores/rules'

const selection = ref<string | null>()
const filter = ref<BoardMode | null>(null)
const notice = ref('')
const list = ref<HTMLElement | null>(null)
const filters = computed(() => [null, ...CHORD_MODES].map(mode => ({
  mode, count: chordCount(mode),
})))
const rows = computed(() => [...CHORD_MODES, null].flatMap(mode =>
  chords.all.filter(rule => matchesMode(rule, filter.value) && (rule.modes?.length === 1 ? rule.modes[0] : null) === mode),
))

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

async function saved(id: string) {
  const rule = chords.all.find(item => item.id === id)
  if (rule && !matchesMode(rule, filter.value)) filterBy(null)
  back('已保存组合键')
  await nextTick()
  const row = Array.from(list.value?.querySelectorAll<HTMLElement>('[data-rule]') ?? []).find(el => el.dataset.rule === id)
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
      <h2>组合键</h2>
      <span class="notice" role="status">{{ liveChord || notice }}</span>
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
    <div class="columns headings"><span>生效档位</span><span>按住</span><span>再按或转动</span><span>执行动作</span></div>
    <div ref="list" class="list">
      <button v-for="rule in rows" :key="rule.id" class="columns rule-row" type="button" :data-rule="rule.id" @click="selection = rule.id">
        <span class="scope" :class="rule.modes?.length === 1 ? modeClass(rule.modes[0]) : ''">
          <i v-if="rule.modes?.length === 1" class="mode-dot" />{{ rule.modes?.join(' / ') ?? '所有档位' }}
        </span>
        <KeycapRow :labels="rule.held.map(keyName)" />
        <span class="trigger"><Icon v-if="rule.trigger < 2" :name="rule.trigger ? 'cw' : 'ccw'" :size="15" />{{ keyName(rule.trigger) }}</span>
        <span class="result"><strong>{{ purpose(rule.action) }}</strong><span v-if="rule.action.kind === 'shortcut'">{{ describeAction(rule.action) }}</span></span>
        <Icon class="open" name="chevron" :size="16" />
      </button>
      <p v-if="!rows.length" class="empty">{{ filter ?? '当前' }} 暂无组合键，点击上方「添加组合键」新建。</p>
    </div>
  </div>
  <div v-if="selection !== undefined" class="detail">
    <ChordEditor :id="selection" @saved="saved" @removed="back('已删除组合键')" @cancel="back()" />
  </div>
</template>

<style scoped>
.overview, .detail { display: flex; flex-direction: column; min-height: 0; flex: 1; }
.detail { container-type: inline-size; }
.detail :deep(.sheet-head h2) { font-size: 17px; }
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
.columns { display: grid; grid-template-columns: 16% 30% 21% 1fr 18px; align-items: center; padding: 0 16px; }
.headings { margin: 0 20px; height: 32px; flex: none; font-size: 12px; color: var(--text-2); }
.list { margin: 0 20px 18px; overflow-y: auto; border: 1px solid var(--border); background: var(--surface); border-radius: 12px; }
.rule-row { width: 100%; min-height: 46px; text-align: left; color: var(--text); font-size: 13px; }
.rule-row + .rule-row { border-top: 1px solid var(--border); }
.rule-row:hover, .rule-row:focus-visible { background: var(--surface-2); }
.scope { color: var(--mode-text, var(--text-2)); font-size: 12px; font-weight: 600; }
.result { flex-wrap: wrap; gap: 3px 10px; padding-block: 5px; }
.result strong { font-weight: 550; }
.result strong:empty { display: none; }
.result span { color: var(--text-2); font-size: 14px; }
.open { color: var(--text-3); }
.empty { text-align: center; padding: 42px 12px; font-size: 14px; color: var(--text-2); }
</style>
