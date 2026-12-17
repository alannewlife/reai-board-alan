import { reactive } from 'vue'

export interface ConfirmRequest {
  title: string
  body: string
  okText?: string
  cancelText?: string
  /** Styles the OK button in the danger color. */
  danger?: boolean
}

export const confirmState = reactive({
  open: false,
  request: { title: '', body: '', okText: '确定', cancelText: '取消', danger: false } as Required<ConfirmRequest>,
})

let resolveOpen: ((ok: boolean) => void) | null = null

/** Shows the in-app confirm dialog and resolves to the user's choice. */
export function askConfirm(request: ConfirmRequest): Promise<boolean> {
  return new Promise((resolve) => {
    confirmState.request = { okText: '确定', cancelText: '取消', danger: false, ...request }
    confirmState.open = true
    resolveOpen = resolve
  })
}

export function answerConfirm(ok: boolean) {
  confirmState.open = false
  resolveOpen?.(ok)
  resolveOpen = null
}
