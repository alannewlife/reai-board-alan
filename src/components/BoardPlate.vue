<script setup lang="ts">
/**
 * The board itself, seen from above and set on a gray mat: keycaps, the knob
 * and the dial as dark hardware on one black plate. The mat takes the edge
 * off the black and carries the labels, so the plate is only the board.
 * Clicking a control opens its settings.
 *
 * What the plate says about each control: a little white light when it is
 * as it left the factory and an amber one when it was changed, a white ring
 * around the one whose settings are open, and the control going down while
 * it is held on the real board. While an application profile is edited, a
 * blue light marks what the profile sets itself, as against what it takes
 * from the default rules, and the edge of the mat is a thin line of the
 * profile's color. The mat's upper edge carries the legend, the choice of
 * what is edited, and the button that resets the whole board.
 */
import { computed, onBeforeUnmount, reactive, ref, watch } from 'vue'
import Icon from './Icon.vue'
import OverflowMenu from './OverflowMenu.vue'
import ProfilePicker from './ProfilePicker.vue'
import { askConfirm } from '../composables/useConfirm'
import { KEY_DEFS, describeKey, isFactoryKey, keyName, modeClass } from '../device/protocol'
import type { BoardMode } from '../device/types'
import { board, isPressed, resetToDefault } from '../stores/board'
import { chordEditor, keyEditor, openEditor, profileEditor } from '../stores/editor'
import { appKeys, editingProfile, keysFor, chordCount, isBound, keyRuleFor, profileColor, profiles } from '../stores/rules'

/**
 * Two rows, as on the board, on a grid of quarter-key units: Tab, New, Esc
 * and the voice key are 4 wide, the Enter column 5.8. Action reaches 2 units
 * into that column: the bite it takes out of Enter's lower left corner.
 */
const caps = [
  { index: 3, area: 'tab', red: false },
  { index: 4, area: 'new', red: false },
  { index: 5, area: 'esc', red: false },
  { index: 8, area: 'enter', red: true },
  { index: 6, area: 'voice', red: true },
  { index: 7, area: 'action', red: false },
]

const legends: Record<number, string> = { 3: 'Tab', 4: 'New', 5: 'Esc', 7: 'Action', 8: 'Enter' }

// Top to bottom beside the switch. CHAT is the middle position: the firmware
// has no contact for it, so it is "the active endpoint was released". The
// endpoints themselves are down the whole time the dial rests on them, which
// is the same thing as being the current position: so they light up as that,
// and never as "pressed".
const positions: { index: number; mode: BoardMode }[] = [
  { index: 9, mode: 'YOLO' },
  { index: 11, mode: 'CHAT' },
  { index: 10, mode: 'PLAN' },
]

const leverAt = computed(() => (board.mode === null ? 'at-none' : `at-${board.mode.toLowerCase()}`))

const feedback = (index: number) => isPressed(index) || lingering.has(index)
const state = (index: number) => ({
  'is-selected': board.selectedKey === index,
  'is-pressed': feedback(index),
})

const flipped = ref(false)
const flipping = ref(false)
const deck = ref<HTMLElement | null>(null)
let flipFrame = 0
let flipAngle = 0

const reverseGroups = [
  { name: '旋钮', kind: 'knob', keys: [{ index: 0, label: '左转' }, { index: 2, label: '按下' }, { index: 1, label: '右转' }] },
  { name: '功能键', kind: 'keys', keys: caps.map(({ index, area }) => ({ index, area, label: keyName(index) })) },
  { name: '拨杆', kind: 'dial', keys: positions.map(({ index, mode }) => ({ index, label: mode })) },
]

/** The keys the profile being edited sets itself; none while the default rules are edited. */
const ownKeys = computed(() => new Set(appKeys.all.filter((rule) => rule.inherited === false).map((rule) => rule.index)))

/** What marks the mat with the profile being edited — its color, along its edge; nothing for the default rules. */
const tone = computed(() => (editingProfile.value ? { 'is-profile': true, [`profile-${profileColor(editingProfile.value)}`]: true } : {}))

const mapping = computed(() => KEY_DEFS.map(({ index }) => {
  const binding = board.bindings[index]
  const rule = keyRuleFor(index)
  const info = describeKey(index, binding, keysFor(board.mode))
  const known = binding !== undefined || rule !== undefined
  const unmapped = info.kind === 'unbound' || info.kind === 'disabled'
  return {
    title: unmapped ? '未映射' : known ? info.title.replace(/（应用）$/, '') : '尚未读取',
    note: info.note,
    known,
    changed: known && !isFactoryKey(index, binding, keysFor(board.mode)),
    /** Set by the profile being edited itself, not taken from the default rules. */
    own: ownKeys.value.has(index),
    /** One of the default rules' settings, followed as it is changed there. */
    inherited: rule?.inherited === true,
    unmapped,
  }
}))

const spoken = (index: number, label = keyName(index)) =>
  `${label}，${mapping.value[index].title}`

const light = (index: number) => ({ 'is-changed': mapping.value[index].changed, 'is-own': mapping.value[index].own })

function editKey(index: number, event: MouseEvent) {
  void openEditor(keyEditor(index), event.currentTarget)
}

function flip(showMappings: boolean) {
  if (showMappings === flipped.value) return
  flipped.value = showMappings
  cancelAnimationFrame(flipFrame)

  const element = deck.value
  const target = showMappings ? 180 : 0
  if (!element || flipAngle === target || window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
    flipAngle = target
    flipping.value = false
    return
  }

  const startAngle = flipAngle
  const start = performance.now()
  const travel = target - startAngle
  const duration = 580 * Math.abs(travel) / 180
  const height = element.getBoundingClientRect().height
  const depth = height / 2
  const geometry = getComputedStyle(element)
  const radius = parseFloat(geometry.getPropertyValue('--chassis-radius'))
  const bevelInset = parseFloat(geometry.getPropertyValue('--bevel-inset'))
  const innerHalfHeight = height / 2 - radius
  const innerHalfDepth = depth / 2 - radius
  const style = element.style
  style.setProperty('--depth', `${depth}px`)
  flipping.value = true

  function drawFrame(now: number) {
    const progress = Math.max(0, Math.min(1, (now - start) / duration))
    const eased = (1 - Math.cos(progress * Math.PI)) / 2
    flipAngle = startAngle + travel * eased
    const radians = flipAngle * Math.PI / 180
    const face = Math.cos(radians)
    const side = Math.sin(radians)
    // Project the rounded body along the horizontal axis as one silhouette.
    const halfSilhouette = radius + innerHalfHeight * Math.abs(face) + innerHalfDepth * side
    // Light the two bevels where the faces roll into the visible side wall.
    const bevelCenter = halfSilhouette + (height / 2) * face
    const bevelOffset = (depth / 2 - bevelInset) * side
    style.setProperty('--flip-angle', `${flipAngle}deg`)
    style.setProperty('--shell-inset', `${height / 2 - halfSilhouette}px`)
    style.setProperty('--reverse-light', `${(1 - face) / 2}`)
    style.setProperty('--side-light', `${side}`)
    // Face details disappear as they turn edge-on, without leaving a row of pixels.
    const detail = Math.max(0, Math.min(1, (Math.abs(face) - .025) / .15))
    style.setProperty('--face-detail', `${detail}`)
    style.setProperty('--front-bevel', `${bevelCenter - bevelOffset}px`)
    style.setProperty('--reverse-bevel', `${bevelCenter + bevelOffset}px`)

    if (progress < 1) flipFrame = requestAnimationFrame(drawFrame)
    else flipping.value = false
  }

  drawFrame(start)
}

/** Puts every control back to its factory binding, after a confirmation. */
async function onResetDefault() {
  const ok = await askConfirm({
    title: '恢复出厂键位？',
    body: '12 个按键的绑定都会改回出厂设置，并立即写入键盘。你改过的绑定会丢失。',
    okText: '恢复默认',
    danger: true,
  })
  if (ok) await resetToDefault()
}

// A short tap can arrive between two paints. Hold its visual feedback briefly.
const knobAngle = ref(0)
const lingering = reactive(new Set<number>())
const timers = new Map<number, ReturnType<typeof setTimeout>>()

// Seen as it happens: a turn that is reported down and up in one go must not slip through.
watch(
  () => board.pressed,
  (pressed, before) => {
    if (pressed.includes(0) && !before.includes(0)) knobAngle.value -= 24
    if (pressed.includes(1) && !before.includes(1)) knobAngle.value += 24

    for (const index of before) {
      // Dial positions have their own persistent light and moving lever.
      if (index >= 9 || pressed.includes(index)) continue
      lingering.add(index)
      clearTimeout(timers.get(index))
      timers.set(index, setTimeout(() => {
        lingering.delete(index)
        timers.delete(index)
      }, index < 2 ? 240 : 95))
    }
  },
  { flush: 'sync' },
)

onBeforeUnmount(() => {
  cancelAnimationFrame(flipFrame)
  timers.forEach((timer) => clearTimeout(timer))
})
</script>

<template>
  <section class="block" :class="tone" aria-label="键盘">
    <div class="labels">
      <span class="legend">
        <span :title="editingProfile ? '沿用默认方案：没有改过' : undefined"><i class="swatch" />出厂</span>
        <span :title="editingProfile ? '沿用默认方案：在默认方案里改过' : undefined"><i class="swatch is-changed" />已改</span>
        <span v-if="editingProfile" title="这个方案自己的设置，别的方案里不受影响"><i class="swatch is-own" />专属</span>
        <span><Icon name="minus-circle" :size="13" />未映射</span>
      </span>
      <div class="face-switch" role="group" aria-label="面板视图">
        <button type="button" :aria-pressed="!flipped" @click="flip(false)">外观</button>
        <button type="button" :aria-pressed="flipped" @click="flip(true)">映射</button>
      </div>
      <div class="tools">
        <ProfilePicker v-if="profiles.length > 0" />
        <button class="btn chord-button" type="button" @click="openEditor(chordEditor(), $event.currentTarget)">
          <span aria-hidden="true">⌘</span>
          组合键 <span class="chord-count" :title="board.mode ? board.mode + ' 档组合键' : '全部组合键'">{{ chordCount(board.mode) }}</span>
        </button>
        <OverflowMenu label="键盘选项" v-slot="{ close }">
          <button type="button" @click="close(); openEditor(profileEditor(), $event.currentTarget)">管理应用方案…</button>
          <hr />
          <button
            type="button"
            :disabled="board.busy || !board.connection || !!board.conflict"
            @click="close(); onResetDefault()"
          >恢复默认键位</button>
        </OverflowMenu>
      </div>
    </div>

    <div ref="deck" class="board-deck" :class="{ 'is-flipping': flipping }">
      <span class="board-shell" aria-hidden="true">
        <span class="board-bevel bevel-front" />
        <span class="board-bevel bevel-reverse" />
      </span>
      <div class="board-turn" :class="{ 'show-reverse': flipped }">
        <div
          class="board board-front"
          :inert="flipped || flipping"
          :aria-hidden="flipped || flipping || undefined"
        >
          <section class="group group-knob" aria-label="旋钮">
            <div class="rig">
              <button
                class="turn"
                :class="{ 'is-selected': board.selectedKey === 0, 'is-pressed': feedback(0) }"
                type="button"
                :data-key="0" :aria-label="spoken(0)" @click="editKey(0, $event)"
              >
                <Icon name="ccw" :size="26" />
                <span class="turn-label">
                  逆时针
                  <span class="turn-indicator" aria-hidden="true">
                    <Icon v-if="mapping[0].unmapped" name="minus-circle" :size="12" />
                    <i v-else-if="isBound(0)" class="led" :class="light(0)" />
                  </span>
                </span>
              </button>
              <div class="well">
                <button class="knob" :class="state(2)" type="button" :data-key="2" :aria-label="spoken(2)" @click="editKey(2, $event)">
                  <span class="knob-rim" :style="{ transform: `rotate(${knobAngle}deg)` }" aria-hidden="true" />
                  <span class="knob-face">按下</span>
                  <i v-if="isBound(2) || feedback(2)" class="led" :class="light(2)" />
                  <Icon v-if="mapping[2].unmapped" name="minus-circle" :size="12" class="unmapped" />
                </button>
              </div>
              <button
                class="turn"
                :class="{ 'is-selected': board.selectedKey === 1, 'is-pressed': feedback(1) }"
                type="button"
                :data-key="1" :aria-label="spoken(1)" @click="editKey(1, $event)"
              >
                <Icon name="cw" :size="26" />
                <span class="turn-label">
                  顺时针
                  <span class="turn-indicator" aria-hidden="true">
                    <Icon v-if="mapping[1].unmapped" name="minus-circle" :size="12" />
                    <i v-else-if="isBound(1)" class="led" :class="light(1)" />
                  </span>
                </span>
              </button>
            </div>
          </section>

          <section class="group group-keys" aria-label="功能键">
            <div class="keys">
              <template v-for="cap in caps" :key="cap.index">
                <!-- Enter is not a rectangle, so it is drawn in two parts on one shape. -->
                <button
                  v-if="cap.area === 'enter'"
                  class="cap area-enter"
                  :class="[{ 'is-red': cap.red }, state(cap.index)]"
                  type="button"
                  :aria-label="spoken(cap.index, legends[cap.index])"
                  :data-key="cap.index"
                  @click="editKey(cap.index, $event)"
                >
                  <span class="shape">
                    <span class="part part-top">
                      <span class="cap-text">{{ legends[cap.index] }}</span>
                      <Icon v-if="mapping[cap.index].unmapped" name="minus-circle" :size="13" class="unmapped" />
                      <i v-if="isBound(cap.index) || feedback(cap.index)" class="led" :class="light(cap.index)" />
                    </span>
                    <span class="part part-bottom" />
                    <span class="edge" />
                  </span>
                </button>
                <button
                  v-else
                  class="cap"
                  :class="[`area-${cap.area}`, { 'is-red': cap.red }, state(cap.index)]"
                  type="button"
                  :aria-label="spoken(cap.index, cap.index === 6 ? '语音' : legends[cap.index])"
                  :data-key="cap.index"
                  @click="editKey(cap.index, $event)"
                >
                  <span class="cap-text">
                    <Icon v-if="cap.index === 6" name="mic" :size="22" />
                    <template v-else>{{ legends[cap.index] }}</template>
                  </span>
                  <Icon v-if="mapping[cap.index].unmapped" name="minus-circle" :size="13" class="unmapped" />
                  <i v-if="isBound(cap.index) || feedback(cap.index)" class="led" :class="light(cap.index)" />
                </button>
              </template>
            </div>
          </section>

          <section class="group group-dial" aria-label="拨杆">
            <div class="dial">
              <button
                v-for="position in positions"
                :key="position.index"
                class="mode"
                :class="[
                  modeClass(position.mode),
                  { 'is-current': board.mode === position.mode, 'is-selected': board.selectedKey === position.index },
                ]"
                type="button"
                :aria-label="spoken(position.index, position.mode)"
                :data-key="position.index"
                @click="editKey(position.index, $event)"
              >
                {{ position.mode }}
                <Icon v-if="mapping[position.index].unmapped" name="minus-circle" :size="12" class="unmapped" />
              </button>
              <!-- Where the dial is; the labels beside it are what can be clicked. -->
              <div class="switch" :class="leverAt" aria-hidden="true">
                <span class="lever" />
              </div>
            </div>
          </section>
        </div>
        <div class="board board-reverse" :inert="!flipped || flipping" :aria-hidden="!flipped || flipping || undefined">
          <i v-for="corner in 4" :key="corner" class="screw" :class="`screw-${corner}`" aria-hidden="true" />
          <section v-for="group in reverseGroups" :key="group.kind" class="map-group" :class="`map-${group.kind}`" :aria-label="group.name">
            <button
              v-for="key in group.keys"
              :key="key.index"
              class="map-key"
              :class="[
                'area' in key ? `map-area-${key.area}` : '',
                {
                  'is-changed': mapping[key.index].changed,
                  'is-own': mapping[key.index].own,
                  'is-selected': board.selectedKey === key.index,
                  'is-virtual-turn': key.index < 2,
                  'is-current': group.kind === 'dial' && board.mode === key.label,
                  'is-pressed': group.kind !== 'dial' && (feedback(key.index)),
                },
              ]"
              type="button"
              :aria-label="spoken(key.index)"
              :title="mapping[key.index].note ?? undefined"
              @click="editKey(key.index, $event)"
            >
              <span class="map-label">
                <span class="map-name">
                  {{ key.label }}
                  <!-- In a profile: what it sets itself against what it takes from the default rules. -->
                  <em v-if="mapping[key.index].own" class="map-tag is-own">专属</em>
                  <em v-else-if="mapping[key.index].inherited" class="map-tag">继承</em>
                </span>
                <Icon v-if="mapping[key.index].unmapped" name="minus-circle" :size="12" />
                <i v-else-if="mapping[key.index].known" class="map-led" />
              </span>
              <strong>{{ mapping[key.index].title }}</strong>
            </button>
          </section>
        </div>
      </div>
    </div>

  </section>
</template>

<style scoped>
/* ----- the mat, and what is written on it ------------------------------------- */

/*
 * A gray mat with the board on it. The labels stand on the mat above the part
 * they name, and the mat is as wide under the board as it is above.
 */
.block {
  position: relative;
  --columns: minmax(0, 290fr) minmax(0, 500fr) minmax(0, 170fr);
  --col-gap: 22px;
  --board-height: 234px;
  --edge: var(--band-edge);
  padding: 0 16px 12px;
  border-radius: 26px;
  background: var(--band);
  box-shadow: inset 0 1px 2px var(--band-edge), inset 0 0 0 1px var(--edge);
}

/*
 * While a profile is edited, the mat is washed in its color and its edge is a
 * thin line of it, as its name is on the home page: a profile is being edited
 * is then seen from the corner of the eye, without reading which one.
 */
.block.is-profile {
  --edge: var(--profile-color);
  background: color-mix(in srgb, var(--profile-color) 9%, var(--band));
}

/* The mat's upper edge: the legend on the left, the whole-board reset on the right. */
.labels {
  display: grid;
  grid-template-columns: 1fr auto 1fr;
  align-items: center;
  gap: 12px;
  height: 46px;
}

.legend {
  display: flex;
  gap: 16px;
  font-size: 11px;
  color: var(--text-2);
}

.legend > span {
  display: inline-flex;
  align-items: center;
  gap: 6px;
}

.face-switch {
  display: inline-flex;
  gap: 2px;
  padding: 3px;
  border: 1px solid var(--band-edge);
  border-radius: 9px;
  background: var(--surface-2);
}

.face-switch button {
  min-width: 54px;
  padding: 3px 10px;
  border: 1px solid transparent;
  border-radius: 6px;
  background: transparent;
  color: var(--text-2);
  font-size: 12px;
}

.face-switch button[aria-pressed='true'] {
  border-color: var(--border);
  background: var(--surface);
  color: var(--text);
  font-weight: 600;
}

.tools, .chord-button {
  display: flex;
  align-items: center;
  gap: 7px;
}

.tools { justify-self: end; }
.chord-button { height: 30px; padding: 0 9px; font-size: 12px; }
.chord-count {
  min-width: 20px;
  padding: 0 4px;
  border-radius: 5px;
  background: var(--surface-2);
  color: var(--text-2);
  text-align: center;
  font-size: 11px;
  font-variant-numeric: tabular-nums;
}

/* The marks are shown the way they look on the board: on a little keycap. */
.swatch {
  position: relative;
  flex: none;
  width: 12px;
  height: 12px;
  border-radius: 3.5px;
  background: var(--cap-face);
  box-shadow: inset 0 0 0 1px var(--cap-edge), 0 1.5px 0 var(--cap-wall);
}

.swatch::after {
  content: '';
  position: absolute;
  top: 2px;
  right: 2px;
  width: 3px;
  height: 3px;
  border-radius: 50%;
  background: var(--board-led);
  box-shadow: 0 0 3px rgb(255 255 255 / 70%);
}

.swatch.is-changed::after {
  background: var(--board-led-changed);
  box-shadow: 0 0 3px rgb(255 180 58 / 70%);
}

.swatch.is-own::after {
  background: var(--board-led-own);
  box-shadow: 0 0 3px rgb(108 184 255 / 70%);
}

/* ----- the plate -------------------------------------------------------------- */

.board {
  display: grid;
  grid-template-columns: var(--columns);
  column-gap: var(--col-gap);
  min-height: var(--board-height);
  padding: 18px;
  border-radius: var(--chassis-radius);
  background: var(--board);
  box-shadow: inset 0 1px 0 var(--board-edge), var(--board-shadow);
}

.board-deck {
  --chassis-radius: 18px;
  --bevel-inset: 4px;
  --reverse-finish: linear-gradient(154deg, #444749, #373a3b 56%, #2d2f30);
  position: relative;
}

.board-turn {
  position: relative;
  display: grid;
}

/* The rotating controls sit above one rounded shell. Its projected outline
 * clips both faces, so their outlines cannot meet as a visible joint. */
.board-shell { display: none; }
.board-deck.is-flipping {
  clip-path: inset(var(--shell-inset) 0 round var(--chassis-radius));
}

.is-flipping .board-shell {
  display: block;
  position: absolute;
  inset: var(--shell-inset) 0;
  isolation: isolate;
  background: var(--board);
  pointer-events: none;
}

.board-shell::before, .board-shell::after {
  content: '';
  position: absolute;
  inset: 0;
}

.board-shell::before {
  background: var(--reverse-finish);
  opacity: var(--reverse-light);
}

.board-shell::after {
  background: linear-gradient(
    to bottom,
    rgb(255 255 255 / 6%),
    transparent 30%,
    transparent 65%,
    rgb(0 0 0 / 13%)
  );
  opacity: var(--side-light);
}

.board-bevel {
  position: absolute;
  z-index: 1;
  inset-inline: 0;
  height: 4px;
  background: linear-gradient(
    to bottom,
    transparent,
    rgb(255 255 255 / 19%) 23%,
    rgb(255 255 255 / 11%) 36%,
    rgb(0 0 0 / 21%) 52%,
    rgb(0 0 0 / 19%) 78%,
    transparent
  );
  -webkit-mask-image: linear-gradient(to right, transparent, #000 16px, #000 calc(100% - 16px), transparent);
  mask-image: linear-gradient(to right, transparent, #000 16px, #000 calc(100% - 16px), transparent);
}

.bevel-front {
  top: clamp(var(--bevel-inset), var(--front-bevel), calc(100% - var(--bevel-inset)));
  opacity: var(--side-light);
  transform: translateY(-50%);
}

.bevel-reverse {
  top: clamp(var(--bevel-inset), var(--reverse-bevel), calc(100% - var(--bevel-inset)));
  opacity: calc(var(--side-light) * .68);
  transform: translateY(-50%) scaleY(-1);
}

/* Keep the regular controls in a flat paint context. Nested live transforms
 * inside a persistent 3D context can invalidate both faces in WebKit. */
.board-front, .board-reverse { grid-area: 1 / 1; }
.board-reverse, .board-turn.show-reverse .board-front { display: none; }
.board-turn.show-reverse .board-reverse { display: grid; }
.board-front[inert], .board-reverse[inert] { pointer-events: none; }
.board-reverse { background: var(--reverse-finish); }

.is-flipping .board-turn {
  transform-style: preserve-3d;
  transform-origin: 50% 50% calc(var(--depth) / -2);
  transform: rotateX(var(--flip-angle));
}

.board-deck.is-flipping .board-turn :is(.board-front, .board-reverse) {
  display: grid;
  backface-visibility: hidden;
  opacity: var(--face-detail);
  background: transparent;
  box-shadow: none;
}

.is-flipping .board-reverse { transform: translateZ(calc(-1 * var(--depth))) rotateX(180deg); }

.map-group {
  display: grid;
  align-self: stretch;
  min-width: 0;
  gap: 5px;
  padding: 5px;
  border: 1px solid rgb(255 255 255 / 13%);
  border-radius: 10px;
}
.map-knob, .map-dial { grid-template-rows: repeat(3, 1fr); }
.map-keys {
  grid-template-columns: repeat(3, minmax(0, 1fr)) minmax(0, 1.4fr);
  grid-template-rows: repeat(2, 1fr);
  grid-template-areas: 'tab new esc enter' 'voice action action enter';
}
.map-area-tab { grid-area: tab; }
.map-area-new { grid-area: new; }
.map-area-esc { grid-area: esc; }
.map-area-voice { grid-area: voice; }
.map-area-action { grid-area: action; }
.map-area-enter { grid-area: enter; }
.map-key {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  justify-content: center;
  gap: 4px;
  min-width: 0;
  padding: 5px 9px;
  border: 1px solid transparent;
  border-radius: 6px;
  background: rgb(10 12 13 / 28%);
  color: #f6f4ef;
  text-align: left;
}
.map-key:hover, .map-key.is-current { border-color: rgb(255 255 255 / 42%); background: rgb(10 12 13 / 45%); }
.map-key.is-pressed { border-color: var(--cap-legend); }
.map-key.is-virtual-turn:is(.is-selected, .is-pressed) { border-color: transparent; outline: none; }
.map-key.is-virtual-turn:is(.is-selected, .is-pressed) .map-label { color: var(--cap-legend); }
.map-key strong {
  max-width: 100%;
  overflow: hidden;
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  line-clamp: 2;
  overflow-wrap: anywhere;
  line-height: 1.25;
  font-size: 14px;
}
.map-label {
  align-self: stretch;
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 4px;
  color: #c4c6c6;
  font-size: 10px;
  font-weight: 700;
  letter-spacing: .075em;
  text-transform: uppercase;
}
.map-name { min-width: 0; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
.map-tag {
  margin-left: 4px;
  font-style: normal;
  font-weight: 500;
  letter-spacing: 0;
  text-transform: none;
  color: #9a9c9c;
}
.map-tag.is-own { color: var(--board-led-own); }
.map-led { width: 5px; height: 5px; border-radius: 50%; background: var(--board-led); flex: none; }
.is-changed .map-led { background: var(--board-led-changed); box-shadow: 0 0 6px rgb(255 180 58 / 55%); }
.is-own .map-led { background: var(--board-led-own); box-shadow: 0 0 6px rgb(108 184 255 / 55%); }
.screw {
  position: absolute;
  width: 8px; height: 8px;
  border: 1px solid #262729;
  border-radius: 50%;
  background: linear-gradient(45deg, #656868 44%, #272929 45% 55%, #7b7d7d 56%);
  box-shadow: inset 0 1px 1px rgb(255 255 255 / 22%), 0 1px 1px #222;
}
.screw-1 { top: 6px; left: 7px; }
.screw-2 { top: 6px; right: 7px; }
.screw-3 { bottom: 6px; left: 7px; }
.screw-4 { bottom: 6px; right: 7px; }

.group {
  min-width: 0;
}

.group-keys { align-self: center; }

/* Reached with the keyboard: a dashed ring, so it is never taken for the selection. */
.board :focus-visible {
  outline: 2px dashed var(--cap-legend);
  outline-offset: 3px;
}

/* A little light on a control that is bound to something: in the keycap's top corner. */
.led {
  position: absolute;
  top: 7px;
  right: 7px;
  display: block;
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--board-led);
  box-shadow: 0 0 6px 1px rgb(255 255 255 / 40%);
}

/* The light of a control that was changed from the factory: amber, told from the white ones at a glance. */
.led.is-changed {
  background: var(--board-led-changed);
  box-shadow: 0 0 6px 1px rgb(255 180 58 / 45%);
}

/* The light of what the profile being edited sets itself. */
.led.is-own {
  background: var(--board-led-own);
  box-shadow: 0 0 6px 1px rgb(108 184 255 / 45%);
}

/* The control whose settings are open. */
.is-selected {
  outline: 2px solid var(--cap-legend);
  outline-offset: 3px;
}

/*
 * The indicator shows an empty mapping. The key still reacts to hardware events.
 */
.unmapped {
  position: absolute;
  top: 7px;
  left: 7px;
  color: var(--cap-legend);
  opacity: 0.75;
}

/* Held down on the board: the control goes down. */
.cap.is-pressed,
.knob.is-pressed {
  top: 3px;
}

.cap.is-pressed .led,
.knob.is-pressed .led {
  box-shadow: 0 0 5px 2px #fff9, 0 0 13px 3px #fff8;
}

.cap.is-pressed .led.is-changed,
.knob.is-pressed .led.is-changed {
  box-shadow: 0 0 5px 2px #ffb43acc, 0 0 13px 3px #ffc061b3;
}

.cap.is-pressed .led.is-own,
.knob.is-pressed .led.is-own {
  box-shadow: 0 0 5px 2px #6cb8ffcc, 0 0 13px 3px #80c1ffb3;
}

/* ----- knob ------------------------------------------------------------------- */

.group-knob {
  container-type: size;
}

/* The dial stands as tall as the keys; its labels and slot are only as tall as they are, so they sit in the middle of it. */
.group-dial {
  display: flex;
  flex-direction: column;
  justify-content: center;
}

.rig {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 4px;
  height: 100%;
}

.turn {
  position: relative;
  flex: 1 1 0;
  min-width: 44px;
  max-width: 72px;
  height: 100%;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 6px;
  border: 0;
  background: transparent;
  color: var(--board-ink);
  font-size: 12.5px;
  font-weight: 500;
  transition: color 0.12s;
}

.turn-label { position: relative; }

.turn-indicator {
  position: absolute;
  inset: calc(100% + 3px) 0 auto;
  display: grid;
  justify-items: center;
  color: var(--board-ink);
}

.turn-indicator .led { position: static; margin-top: 3px; }

.turn:is(:hover, :focus-visible, .is-pressed, .is-selected) {
  color: var(--cap-legend);
}

.board .turn:is(.is-selected, :focus-visible) { outline: none; }
.turn:focus-visible .turn-label {
  text-decoration: underline;
  text-underline-offset: 3px;
}

/* The knob sits in a round well. */
.well {
  flex: none;
  padding: 8px;
  border-radius: 50%;
  background: var(--board-recess);
  box-shadow: inset 0 2px 5px rgb(0 0 0 / 60%), inset 0 0 0 1px rgb(0 0 0 / 25%), inset 0 -1px 0 var(--board-edge);
}

/* A knurled ring around a flat top. */
.knob {
  position: relative;
  display: grid;
  place-items: center;
  width: 110px;
  height: 110px;
  padding: 0;
  border: 0;
  border-radius: 50%;
  background: var(--knob-groove);
  box-shadow: 0 4px 0 var(--cap-wall), 0 7px 10px rgb(0 0 0 / 45%), inset 0 1px 0 rgb(255 255 255 / 14%);
  top: 0;
  transition: box-shadow 0.08s, top 0.08s;
}

.knob-rim {
  position: absolute;
  inset: 0;
  border-radius: inherit;
  background: repeating-conic-gradient(var(--knob-ridge) 0deg 3deg, var(--knob-groove) 3deg 6deg);
  pointer-events: none;
}

.knob-rim::after {
  content: '';
  position: absolute;
  top: 4%;
  left: calc(50% - 1.5px);
  width: 3px;
  height: 7%;
  border-radius: 3px;
  background: var(--board-ink);
}

@media (prefers-reduced-motion: no-preference) {
  .knob-rim { transition: transform 140ms ease-out; }
}

/* As large as the room the two arrows leave, and never taller than the tray. */
@supports (width: 1cqh) {
  .knob {
    width: min(100cqh - 16px, 100cqw - 108px, 160px);
    height: auto;
    aspect-ratio: 1;
  }
}

.knob.is-selected {
  outline-offset: 4px;
}

.knob:hover:not(.is-pressed) {
  filter: brightness(1.15);
}

.knob.is-pressed {
  box-shadow: 0 1px 0 var(--cap-wall), 0 3px 5px rgb(0 0 0 / 45%);
}

/* Like a keycap, pressed shows on the top, not on the knurling. */
.knob.is-pressed .knob-face {
  box-shadow: inset 0 0 0 1.5px var(--cap-legend), inset 0 -3px 6px rgb(0 0 0 / 45%);
}

/* On the rim, at two o'clock. */
.knob .led {
  top: 9%;
  right: 9%;
}

.knob .unmapped { top: 12%; left: 12%; }

.knob-face {
  position: relative;
  display: grid;
  place-items: center;
  width: 78%;
  height: 78%;
  border-radius: 50%;
  background: radial-gradient(circle at 50% 30%, var(--knob-face-light), var(--knob-face) 68%);
  box-shadow: inset 0 1px 1px rgb(255 255 255 / 8%), inset 0 -3px 6px rgb(0 0 0 / 45%), 0 0 0 1px rgb(0 0 0 / 35%);
  color: var(--cap-legend);
  font-size: 13px;
  font-weight: 500;
  letter-spacing: 0.04em;
  text-indent: 0.04em;
}

/* ----- keys ------------------------------------------------------------------- */

/*
 * No gaps between the cells: each keycap keeps 4px off its cell, so the gaps
 * are 8px and Enter's parts can be placed exactly on the cell edges.
 */
.keys {
  display: grid;
  grid-template-columns: 4fr 4fr 4fr 2fr 3.8fr;
  grid-template-rows: 1fr 1fr;
  grid-template-areas:
    'tab new esc . .'
    'voice action action action .';
  padding: 5px;
  border-radius: 14px;
  background: var(--board-recess);
  box-shadow: inset 0 2px 5px rgb(0 0 0 / 55%), inset 0 0 0 1px rgb(0 0 0 / 22%), inset 0 -1px 0 var(--board-edge);
}

.cap {
  /* What the keycap is made of; the red ones change only this. */
  --face: var(--cap-face);
  --face-hover: var(--cap-face-hover);
  --face-down: var(--cap-face-down);
  --wall: var(--cap-wall);
  position: relative;
  z-index: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 3px;
  min-width: 0;
  min-height: 72px;
  margin: 4px;
  padding: 4px;
  border: 0;
  border-radius: 10px;
  background: var(--face);
  /* The wall under the top, the shadow it throws, a light edge on top and a dark one all round. */
  box-shadow: 0 3px 0 var(--wall), 0 5px 8px rgb(0 0 0 / 45%), inset 0 1px 0 var(--board-edge), inset 0 0 0 1px var(--cap-edge);
  color: var(--cap-legend);
  font-size: 14px;
  font-weight: 600;
  letter-spacing: 0.07em;
  text-indent: 0.07em;
  text-transform: uppercase;
  top: 0;
  transition: background 0.1s, box-shadow 0.08s, top 0.08s;
}

.cap.is-red {
  --face: var(--cap-red);
  --face-hover: var(--cap-red-hover);
  --face-down: var(--cap-red-down);
  --wall: var(--cap-red-wall);
}

/* On top of its neighbours, so its ring and shadow are not covered. */
.cap.is-pressed,
.cap.is-selected {
  z-index: 1;
}

.cap:hover:not(.is-pressed):not(.area-enter) {
  --face: var(--face-hover);
  background: var(--face);
}

.cap.is-pressed:not(.area-enter) {
  --face: var(--face-down);
  background: var(--face);
  box-shadow: 0 0 0 var(--wall), 0 2px 3px rgb(0 0 0 / 45%), inset 0 0 0 1.5px var(--cap-legend);
}

.cap-text {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 3px;
}

.area-tab {
  grid-area: tab;
}

.area-new {
  grid-area: new;
}

.area-esc {
  grid-area: esc;
}

.area-voice {
  grid-area: voice;
}

.area-action {
  grid-area: action;
}

/* ----- Enter: one keycap in two parts ----------------------------------------- */

.area-enter {
  grid-area: 1 / 4 / 3 / 6;
  margin: 0;
  padding: 0;
  background: transparent;
  box-shadow: none;
}

.area-enter:hover:not(.is-pressed) {
  --face: var(--face-hover);
}

.area-enter.is-pressed {
  --face: var(--face-down);
}

/* A rectangle's ring would run across Action, so the ring follows the shape instead. */
.area-enter.is-selected,
.area-enter:focus-visible {
  outline: none;
}

/* Reached with the keyboard: it lights up instead, which is not the ring that means "open". */
.area-enter:focus-visible .shape {
  filter: brightness(1.3) drop-shadow(0 2px 8px rgb(0 0 0 / 45%));
}

/* Carries the shadow, which follows whatever its parts cover. */
.shape {
  position: absolute;
  inset: 0;
  filter: drop-shadow(0 2px 8px rgb(0 0 0 / 45%));
}

.area-enter.is-selected .shape {
  filter: drop-shadow(1.5px 0 0 var(--cap-legend)) drop-shadow(-1.5px 0 0 var(--cap-legend)) drop-shadow(0 1.5px 0 var(--cap-legend)) drop-shadow(
      0 -1.5px 0 var(--cap-legend)
    ) drop-shadow(0 2px 8px rgb(0 0 0 / 45%));
}

.part {
  position: absolute;
  background: var(--face);
  transition: box-shadow 0.08s;
}

.part-top {
  /* Ends where the row of Tab and Esc ends: 4px above the middle, like theirs. */
  top: 4px;
  right: 4px;
  bottom: calc(50% + 4px);
  left: 4px;
  display: grid;
  place-items: center;
  border-radius: 10px 10px 0 10px;
  box-shadow: 0 3px 0 var(--wall), inset 1px 0 0 var(--cap-edge), inset -1px 0 0 var(--cap-edge), inset 0 1px 0 var(--board-edge);
}

/* From where Action ends, and up over the top part's wall, so both read as one piece. */
.part-bottom {
  top: calc(50% - 4px);
  right: 4px;
  bottom: 4px;
  left: calc(34.48% + 4px);
  border-radius: 0 0 10px 10px;
  box-shadow: 0 3px 0 var(--wall), inset 1px 0 0 var(--cap-edge), inset -1px 0 0 var(--cap-edge), inset 0 -1px 0 var(--cap-edge);
}

/* The underside of the part that hangs over Action. */
.edge {
  position: absolute;
  left: 4px;
  bottom: calc(50% + 4px);
  width: 34.48%;
  height: 10px;
  border-bottom-left-radius: 10px;
  background: linear-gradient(var(--cap-edge), var(--cap-edge)) bottom / 100% 1px no-repeat;
}

.area-enter.is-pressed .part-top {
  box-shadow: 0 0 0 var(--wall), inset 1.5px 0 0 var(--cap-legend), inset -1.5px 0 0 var(--cap-legend), inset 0 1.5px 0 var(--cap-legend);
}

.area-enter.is-pressed .part-bottom {
  box-shadow: 0 0 0 var(--wall), inset 1.5px 0 0 var(--cap-legend), inset -1.5px 0 0 var(--cap-legend), inset 0 -1.5px 0 var(--cap-legend);
}

.area-enter.is-pressed .edge {
  background: linear-gradient(var(--cap-legend), var(--cap-legend)) bottom / 100% 1.5px no-repeat;
}

.part-top .led {
  top: 3px;
  right: 3px;
}

.part-top .unmapped {
  top: 3px;
  left: 3px;
}

/* ----- dial -------------------------------------------------------------------- */

.dial {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 24px;
  grid-template-rows: 1fr 1fr 1fr;
  grid-template-areas:
    'yolo switch'
    'chat switch'
    'plan switch';
  gap: 14px 10px;
}

/* The labels, in the order of `positions`. */
.mode:nth-child(1) {
  grid-area: yolo;
}

.mode:nth-child(2) {
  grid-area: chat;
}

.mode:nth-child(3) {
  grid-area: plan;
}

/* A backlit label: outlined while off, lit while the dial is on it. */
.mode {
  display: flex;
  align-items: center;
  justify-content: center;
  min-width: 0;
  min-height: 34px;
  padding: 0 6px;
  border: 1px solid color-mix(in srgb, var(--mode-color) 45%, transparent);
  border-radius: 8px;
  background: transparent;
  color: var(--mode-dim);
  font-size: 12.5px;
  font-weight: 700;
  letter-spacing: 0.1em;
  text-indent: 0.1em;
  transition: background 0.15s, border-color 0.15s, color 0.15s, box-shadow 0.15s;
}

.mode:hover:not(.is-current) {
  border-color: var(--mode-color);
  color: var(--cap-legend);
}

.mode.is-current {
  border-color: var(--mode-color);
  background: var(--mode-color);
  color: var(--mode-ink);
  box-shadow: 0 0 12px -1px var(--mode-color), inset 0 1px 0 rgb(255 255 255 / 22%);
}

.mode .unmapped {
  position: static;
  margin-left: 5px;
  color: inherit;
}

/* The slot the silver switch moves in. */
.switch {
  grid-area: switch;
  position: relative;
  border-radius: 12px;
  background: var(--board-recess);
  box-shadow: inset 0 1px 4px rgb(0 0 0 / 65%), inset 0 0 0 1px rgb(0 0 0 / 25%), inset 0 -1px 0 var(--board-edge);
}

.lever {
  position: absolute;
  left: 4.5px;
  top: calc(50% - 17px);
  width: 15px;
  height: 34px;
  border-radius: 7.5px 7.5px 4px 4px;
  background: linear-gradient(100deg, var(--switch-silver), #c2c4c3 60%, var(--switch-silver-deep));
  box-shadow: inset 0 1px 0 rgb(255 255 255 / 38%), inset 0 -2px 0 rgb(0 0 0 / 25%), 0 3px 6px rgb(0 0 0 / 45%);
}

.at-yolo .lever {
  top: 6px;
}

.at-plan .lever {
  top: calc(100% - 40px);
}

/* Not connected: where the dial is stays unknown, so the switch is only suggested. */
.at-none .lever {
  opacity: 0.45;
}

@media (prefers-reduced-motion: no-preference) {
  .lever {
    transition: top 0.22s cubic-bezier(.22, .75, .25, 1);
  }
}
</style>
