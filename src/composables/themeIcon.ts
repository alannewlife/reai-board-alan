import { onScopeDispose, ref, watch, type Ref } from 'vue'
import type { ThemeSetting } from './useTheme'

/**
 * The theme toggle's icon: a sun, a moon, a monitor. Each is one closed line
 * and eight short strokes, and all three have the same curves and strokes,
 * only at other places — so any moment between two of them is drawn by moving
 * every number from one to the other. A stroke a shape has no use for (the
 * moon has no rays) has no length and lies on the line, which covers it.
 */
type Pt = [number, number]
type Shape = { outline: number[]; strokes: number[] }

const CENTER: Pt = [12, 12]

const rounded = (n: number) => Math.round(n * 100) / 100

const onCircle = (center: Pt, radius: number, angle: number): Pt => [
  center[0] + radius * Math.cos(angle),
  center[1] + radius * Math.sin(angle),
]

/** A straight stretch, in the form every curve takes here: two handles and where it ends. */
function line(from: Pt, to: Pt): number[] {
  return [
    from[0] + (to[0] - from[0]) / 3,
    from[1] + (to[1] - from[1]) / 3,
    from[0] + ((to[0] - from[0]) * 2) / 3,
    from[1] + ((to[1] - from[1]) * 2) / 3,
    to[0],
    to[1],
  ].map(rounded)
}

/** A stretch of a circle, as `curves` curves. `turn` is how far round: clockwise when positive. */
function arc(center: Pt, radius: number, from: number, turn: number, curves: number): number[] {
  const step = turn / curves
  const handle = ((4 / 3) * Math.tan(step / 4)) * radius
  // The handles stand on the circle at each end of a curve and point along the way.
  const handleAt = (angle: number): Pt => [-Math.sin(angle) * handle, Math.cos(angle) * handle]
  const out: number[] = []
  for (let i = 0; i < curves; i++) {
    const start = onCircle(center, radius, from + i * step)
    const end = onCircle(center, radius, from + (i + 1) * step)
    const [sx, sy] = handleAt(from + i * step)
    const [ex, ey] = handleAt(from + (i + 1) * step)
    out.push(
      rounded(start[0] + sx),
      rounded(start[1] + sy),
      rounded(end[0] - ex),
      rounded(end[1] - ey),
      rounded(end[0]),
      rounded(end[1]),
    )
  }
  return out
}

/** A closed line: where it starts, then its curves. Every icon has sixteen. */
function closed(start: Pt, ...curves: number[][]): number[] {
  return [start[0], start[1], ...curves.flat()].map(rounded)
}

/** Eight strokes, each from one point to another; one given a single point has no length. */
function strokes(...pairs: [Pt, Pt?][]): number[] {
  return pairs.flatMap(([from, to = from]) => [from[0], from[1], to[0], to[1]]).map(rounded)
}

function sun(): Shape {
  const outline = closed(onCircle(CENTER, 4.25, -Math.PI / 2), arc(CENTER, 4.25, -Math.PI / 2, 2 * Math.PI, 16))
  const rays = Array.from({ length: 8 }, (_, k): [Pt, Pt] => {
    const angle = -Math.PI / 2 + (k * Math.PI) / 4
    return [onCircle(CENTER, 7.25, angle), onCircle(CENTER, 9, angle)]
  })
  return { outline, strokes: strokes(...rays) }
}

function moon(): Shape {
  // Two circles of one size, the second 5.5 to the right of the first: what the first keeps is the moon.
  const radius = 8.5
  const inner: Pt = [17.5, 12]
  const across = (inner[0] - CENTER[0]) / 2
  const beside = Math.sqrt(radius * radius - across * across)
  const horn: Pt = [inner[0] - across, CENTER[1] - beside]
  // Where the top horn stands seen from the inner circle's middle (up and to the left)…
  const atInner = Math.atan2(-beside, -across)
  // …and where the bottom horn stands seen from the outer circle's middle.
  const atOuter = Math.atan2(beside, across)
  const outline = closed(
    horn,
    // Down the inside edge to the bottom horn, the short way round,
    arc(inner, radius, atInner, -2 * (Math.PI + atInner), 8),
    // and back up the outside edge, the long way.
    arc(CENTER, radius, atOuter, 2 * (Math.PI - atOuter), 8),
  )
  // The moon draws nothing beside its line: the eight strokes rest on it, spread from horn to horn.
  const degree = Math.PI / 180
  const rest: Pt[] = [
    horn,
    onCircle(inner, radius, 215 * degree),
    onCircle(inner, radius, 180 * degree),
    onCircle(inner, radius, 145 * degree),
    [horn[0], 2 * CENTER[1] - horn[1]],
    onCircle(CENTER, radius, 125 * degree),
    onCircle(CENTER, radius, 180 * degree),
    onCircle(CENTER, radius, 235 * degree),
  ]
  return { outline, strokes: strokes(...rest.map((at): [Pt] => [at])) }
}

function monitor(): Shape {
  // The screen, with the stand and foot hanging from the middle of its lower edge.
  const [left, top, right, bottom] = [3, 4, 21, 16]
  const corner = 3
  const middle = (top + bottom) / 2
  const outline = closed(
    [12, top],
    line([12, top], [right - corner, top]),
    arc([right - corner, top + corner], corner, -Math.PI / 2, Math.PI / 2, 2),
    line([right, top + corner], [right, middle]),
    line([right, middle], [right, bottom - corner]),
    arc([right - corner, bottom - corner], corner, 0, Math.PI / 2, 2),
    line([right - corner, bottom], [12, bottom]),
    line([12, bottom], [left + corner, bottom]),
    arc([left + corner, bottom - corner], corner, Math.PI / 2, Math.PI / 2, 2),
    line([left, bottom - corner], [left, middle]),
    line([left, middle], [left, top + corner]),
    arc([left + corner, top + corner], corner, Math.PI, Math.PI / 2, 2),
    line([left + corner, top], [12, top]),
  )
  // Where the sun's rays stand, two of them become the foot and the stand;
  // the others rest on the screen's edge until the sun has need of them again.
  const stand = strokes(
    [[12, top]],
    [[right - corner, top]],
    [[right, middle]],
    [
      [15.5, 20],
      [8.5, 20],
    ],
    [
      [12, bottom],
      [12, 20],
    ],
    [[left + corner, bottom]],
    [[left, middle]],
    [[left + corner, top]],
  )
  return { outline, strokes: stand }
}

const ICONS: Record<ThemeSetting, Shape> = { light: sun(), dark: moon(), system: monitor() }

function between(from: Shape, to: Shape, place: number): Shape {
  const move = (a: number[], b: number[]) => a.map((v, i) => v + (b[i] - v) * place)
  return { outline: move(from.outline, to.outline), strokes: move(from.strokes, to.strokes) }
}

function outlinePath(n: number[]): string {
  let d = `M${n[0]} ${n[1]}`
  for (let i = 2; i < n.length; i += 6) d += `C${n.slice(i, i + 6).join(' ')}`
  return `${d}Z`
}

function strokesPath(n: number[]): string {
  let d = ''
  for (let i = 0; i < n.length; i += 4) d += `M${n[i]} ${n[i + 1]}L${n[i + 2]} ${n[i + 3]}`
  return d
}

// The spring the reference toggle moves with: it settles in about 0.4 s and hardly bounces.
const STIFFNESS = 170
const DAMPING = 26

/**
 * The two paths of the toggle's icon. They change shape whenever `setting`
 * does, springing from the icon of the setting left to the one arrived at.
 */
export function useThemeIcon(setting: Ref<ThemeSetting>) {
  const reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)')
  let shape = ICONS[setting.value]
  let target = shape
  // 0 is where the move started, 1 the shape it moves to; the spring may pass it a little.
  let place = 1
  let speed = 0
  let frame = 0
  let last = 0
  const outline = ref('')
  const strokes = ref('')

  const draw = () => {
    const now = between(shape, target, place)
    outline.value = outlinePath(now.outline)
    strokes.value = strokesPath(now.strokes)
  }

  const stop = () => {
    cancelAnimationFrame(frame)
    frame = 0
  }

  const step = (now: number) => {
    // A frame that took long must not make the icon jump.
    const dt = Math.min((now - last) / 1000, 0.1)
    last = now
    speed += (-STIFFNESS * (place - 1) - DAMPING * speed) * dt
    place += speed * dt
    if (Math.abs(place - 1) < 0.001 && Math.abs(speed) < 0.01) {
      place = 1
      speed = 0
      frame = 0
    } else {
      frame = requestAnimationFrame(step)
    }
    draw()
  }

  const settle = () => {
    stop()
    place = 1
    speed = 0
    draw()
  }

  watch(setting, (next) => {
    // From wherever the last move had got to, so a click mid-move carries on from there.
    shape = between(shape, target, place)
    target = ICONS[next]
    if (reducedMotion.matches) {
      settle()
      return
    }
    stop()
    place = 0
    speed = 0
    last = performance.now()
    frame = requestAnimationFrame(step)
  })

  // Whoever asks for less motion gets an icon that simply changes.
  reducedMotion.addEventListener('change', () => {
    if (reducedMotion.matches) settle()
  })
  onScopeDispose(stop)

  draw()
  return { outline, strokes }
}
