import { createApp } from 'vue'
import { isTauri } from '@tauri-apps/api/core'
import App from './App.vue'
import './styles/theme.css'
import './styles/drawer.css'
import { logError } from './log'
import { showToast } from './stores/board'

createApp(App).mount('#app')

if (isTauri()) {
  // A rejected promise would otherwise vanish without a trace.
  window.addEventListener('unhandledrejection', (event) => {
    const reason = event.reason
    logError('未处理的错误', reason)
    showToast(`出错了：${reason instanceof Error ? reason.message : String(reason)}`, 'error')
  })
}
