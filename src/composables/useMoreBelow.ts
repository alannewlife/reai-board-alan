import { nextTick, onBeforeUnmount, onMounted, ref, watch, type Ref } from 'vue'

/**
 * For a sheet body that may scroll: `moreBelow` is true while content is cut
 * off at the bottom, so its edge can be faded and a cut-off keyboard reads as
 * "scroll" rather than as broken layout. `causes` is whatever changes the
 * body's content or height.
 */
export function useMoreBelow(bodyEl: Ref<HTMLElement | null>, causes: () => unknown) {
  const moreBelow = ref(false)

  function update() {
    const el = bodyEl.value
    moreBelow.value = !!el && el.scrollHeight - el.scrollTop - el.clientHeight > 2
  }

  let observer: ResizeObserver | null = null
  onMounted(() => {
    observer = new ResizeObserver(update)
  })
  onBeforeUnmount(() => observer?.disconnect())

  watch(bodyEl, (el, previous) => {
    if (previous) observer?.unobserve(previous)
    if (el) {
      observer?.observe(el)
      update()
    }
  })

  watch(causes, async () => {
    await nextTick()
    update()
  })

  return { moreBelow, update }
}
