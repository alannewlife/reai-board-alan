<script setup lang="ts">
import { onMounted, watch } from 'vue'
import { isTauri } from '@tauri-apps/api/core'
import BoardPlate from './components/BoardPlate.vue'
import ConfigurationWindow from './components/ConfigurationWindow.vue'
import ConflictDialog from './components/ConflictDialog.vue'
import ConfirmDialog from './components/ConfirmDialog.vue'
import DeviceCard from './components/DeviceCard.vue'
import TitleBar from './components/TitleBar.vue'
import ToastHost from './components/ToastHost.vue'
import { board, describeError, initBoard, showToast } from './stores/board'
import { connectEditor, editor, isConfigurationWindow, openingEditor, startEditorHost } from './stores/editor'
import { adoptKeyboardBindings, givePendingFactoryCodes, initRules } from './stores/rules'
import { syncWindowTheme } from './windowTheme'

const native = isTauri()

onMounted(() => {
  syncWindowTheme()
  if (isConfigurationWindow) {
    void connectEditor().catch((error) => showToast(`无法载入设置：${describeError(error)}`, 'error'))
    return
  }
  void initBoard()
  const rulesReady = initRules().then(async () => {
    // Keys still carrying a binding on the keyboard are the app's now: the first chance to take them over.
    adoptKeyboardBindings()
    if (board.bindings.length > 0) await givePendingFactoryCodes()
  })
  startEditorHost(rulesReady)
})

// Every time the keyboard's keys come in is a chance to give it what it still owes.
watch(
  () => board.bindings,
  (bindings) => {
    if (!isConfigurationWindow && bindings.length > 0) void givePendingFactoryCodes()
  },
)
</script>

<template>
  <div v-if="!isConfigurationWindow" class="app" :inert="!!editor || openingEditor">
    <TitleBar />
    <main class="page">
      <DeviceCard />
      <BoardPlate class="board-block" />
      <div class="board-feedback" role="status">
        <span v-if="board.toast" :class="{ 'is-error': board.toast.kind === 'error' }">
          {{ board.toast.text }}
        </span>
      </div>
    </main>
  </div>
  <ConfigurationWindow v-if="isConfigurationWindow || (!native && editor)" />
  <ConflictDialog v-if="!isConfigurationWindow && !editor" />
  <ConfirmDialog />
  <ToastHost v-if="(isConfigurationWindow || (!native && editor)) && !board.toast?.inline" />
</template>

<style scoped>
.app {
  display: flex;
  flex-direction: column;
  height: 100%;
}

.app[inert] { pointer-events: none; }

.page {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 8px 24px 0;
}

.board-block {
  margin-top: 12px;
}

.board-feedback {
  display: grid;
  align-content: center;
  min-height: 28px;
  color: var(--text-2);
  font-size: 13px;
  line-height: 14px;
  text-align: center;
  white-space: pre-line;
  overflow-wrap: anywhere;
}

.board-feedback .is-error {
  color: var(--accent-text);
}
</style>
