import { nextTick, watch, type Ref } from 'vue'

/**
 * A sheet takes focus when it opens — so Esc and Tab work from the first key,
 * not only after clicking inside it — and gives focus back to what opened it.
 */
export function useSheetFocus(isOpen: () => boolean, panel: Ref<HTMLElement | null>): void {
  let opener: HTMLElement | null = null
  watch(
    isOpen,
    async (open, wasOpen) => {
      if (open) {
        if (!wasOpen && document.activeElement instanceof HTMLElement) opener = document.activeElement
        await nextTick()
        panel.value?.focus({ preventScroll: true })
      } else {
        opener?.focus({ preventScroll: true })
        opener = null
      }
    },
    { immediate: true },
  )
}
