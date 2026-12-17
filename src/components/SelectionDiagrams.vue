<script setup lang="ts">
defineProps<{ hold: boolean; canHold: boolean }>()
const examples = [
  { hold: false, title: '选择开关', steps: ['按一下', '转动旋钮', '再按一下'], note: '两次按键之间，手可以松开' },
  { hold: true, title: '按住选择', steps: ['按下', '按住并转动', '松开'], note: '转动期间，手指持续按住键' },
]
</script>

<template>
  <div class="examples">
    <figure v-for="item in examples" :key="item.title" :class="{ current: hold === item.hold && (!hold || canHold) }">
      <figcaption>{{ item.title }}</figcaption>
      <p>{{ item.note }}</p>
      <ol>
        <li v-for="(step, i) in item.steps" :key="step">
          <svg v-if="i === 1" viewBox="0 0 68 58" aria-hidden="true">
            <circle cx="34" cy="34" r="18" fill="var(--surface-3)" stroke="var(--border-strong)" />
            <circle cx="34" cy="31" r="18" fill="var(--key-bg)" stroke="var(--border-strong)" />
            <circle cx="34" cy="31" r="14" fill="none" stroke="var(--border)" />
            <path d="M40 21l3 -4 M15 15A25 25 0 0 1 53 15 M53 8v7h-7" class="motion" />
          </svg>
          <svg v-else viewBox="0 0 68 58" aria-hidden="true">
            <g :transform="item.hold && i === 0 ? 'translate(0 5)' : undefined">
              <rect x="12" y="22" width="44" :height="item.hold && i === 0 ? 25 : 30" rx="7" fill="var(--surface-3)" stroke="var(--border-strong)" />
              <rect x="12" y="21" width="44" height="24" rx="7" fill="var(--key-bg)" stroke="var(--border-strong)" />
              <path d="M27 33h14" stroke="var(--text-3)" stroke-width="2" stroke-linecap="round" />
            </g>
            <path class="motion" :d="item.hold && i === 2 ? 'M34 16V4m-5 5 5-5 5 5' : 'M34 4v12m-5-5 5 5 5-5'" />
          </svg>
          {{ step }}
        </li>
      </ol>
      <svg class="timing" viewBox="0 0 300 34" preserveAspectRatio="none" aria-hidden="true">
        <path d="M6 25H294" stroke="var(--border)" stroke-dasharray="3 4" />
        <path class="motion" :d="item.hold ? 'M6 25H50V8H250V25H294' : 'M6 25H40V8H60V25H240V8H260V25H294'" />
      </svg>
      <div class="result">保留选区<span>今天<mark>天气很好</mark>。</span></div>
    </figure>
  </div>
</template>

<style scoped>
.examples { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; margin-top: 18px; }
figure { padding: 16px 12px 13px; background: var(--surface); border: 1px solid var(--border); border-radius: 13px; text-align: center; font-size: 12px; color: var(--text-2); }
.current { border-color: var(--accent); }
figcaption { color: var(--text); font-size: 15px; font-weight: 600; margin-bottom: 4px; }
.current figcaption { color: var(--accent-text); }
ol { display: grid; grid-template-columns: repeat(3, 1fr); margin-top: 15px; color: var(--text); }
li { position: relative; }
li + li::before { content: '→'; position: absolute; left: 0; transform: translateX(-50%); top: 15px; color: var(--text-3); font-size: 17px; }
li svg { width: 62px; margin: 0 auto 5px; }
.motion { fill: none; stroke: var(--accent); stroke-width: 2; stroke-linejoin: round; stroke-linecap: round; }
.timing { width: 100%; height: 30px; margin: 6px 0 10px; }
.result { display: flex; align-items: center; justify-content: center; gap: 12px; border-top: 1px solid var(--border); padding-top: 11px; }
.result span { font-size: 14px; color: var(--text); }
mark { background: var(--accent-soft-strong); color: inherit; padding: 2px 0; }
</style>
