<script setup lang="ts">
import { computed } from 'vue'
import OverflowMenu from './OverflowMenu.vue'
import type { SearchState } from '../device/types'
import { board, installMic, openInputMonitoringSettings, uninstallMic } from '../stores/board'

const MIC_HINT = '在其他软件的麦克风设置里选 ReAI-Vibe-Board'

/** Written while no keyboard is connected: what Alan does about it, then what the person can. */
const DISCONNECTED: Record<SearchState, string> = {
  usb_only: '未连接 · 请用 USB 线连接键盘',
  bluetooth: '未连接 · 正在用蓝牙找键盘 · 按一下键盘唤醒它',
  bound_elsewhere: '未连接 · 键盘已绑定到另一台电脑 · 请用 USB 线连接键盘',
}

const keyboardLine = computed(() => {
  if (board.conflict) return `被 ${board.conflict.join('、')} 占用 · 请先退出它`
  if (board.blocker) return board.blocker
  const info = board.deviceInfo
  if (!board.connection || !info) return DISCONNECTED[board.search]
  const parts = [info.connection === 'usb' ? 'USB 已连接' : '蓝牙已连接']
  if (info.firmwareVersion) parts.push(`固件 v${info.firmwareVersion}`)
  if (info.battery > 0) parts.push(`电量 ${info.battery}%${info.charging ? ' · 充电中' : ''}`)
  return parts.join(' · ')
})

/** How the microphone is doing, in a word or two. */
const micStatus = computed(() => {
  if (!board.mic.installed) return '未安装'
  switch (board.mic.status) {
    case 'streaming':
      return '送声中'
    case 'busy':
      return '被其他应用占用 · 退出占用它的应用后会自动恢复'
    case 'unsupported':
      return '当前固件或连接方式不支持板载麦克风'
    default:
      return '空闲'
  }
})

/** What to do in other apps to use it; nothing to say while it is not working. */
const micHint = computed(() => {
  if (!board.mic.installed) return `安装后${MIC_HINT}`
  return board.mic.status === 'streaming' || board.mic.status === 'idle' ? MIC_HINT : null
})

const micLine = computed(() => [micStatus.value, micHint.value].filter(Boolean).join(' · '))

const keyboardOnline = computed(() => !!board.connection && !board.conflict)

/** Only the person can grant it; the button takes them where that is done. */
const needsInputMonitoring = computed(() => board.blocker?.includes('输入监控') ?? false)

/** With no keyboard there is nothing to install the microphone for: "去设置" is the way out then. */
const showMicButton = computed(() => !needsInputMonitoring.value || board.mic.installed)

/**
 * Something is wrong with the keyboard and the window says what to do about
 * it, at length. The microphone is not streaming then anyway, so its line
 * gives up the room. The two longer "not connected" lines count as well.
 */
const keyboardNeedsRoom = computed(
  () => board.blocker !== null || board.conflict !== null || board.search !== 'usb_only',
)
</script>

<template>
  <!-- Connection and microphone messages can wrap when they need attention. -->
  <section class="device-card" :class="{ 'keyboard-needs-room': keyboardNeedsRoom, 'mic-needs-room': board.mic.status === 'busy' || board.mic.status === 'unsupported' }">
    <div class="cell cell-keyboard" :title="keyboardLine">
      <i class="led" :class="{ on: keyboardOnline }" />
      <div class="text">
        <h2>连接状态</h2>
        <p>{{ keyboardLine }}</p>
      </div>
    </div>
    <div class="cell cell-mic" :title="micLine">
      <i class="led" :class="{ on: board.mic.status === 'streaming' }" />
      <div class="text">
        <h2>麦克风</h2>
        <p>
          {{ micStatus }}<span v-if="micHint" class="mic-hint"> · {{ micHint }}</span>
        </p>
      </div>
    </div>
    <button v-if="needsInputMonitoring" class="btn" type="button" @click="openInputMonitoringSettings">去设置</button>
    <OverflowMenu v-if="showMicButton && board.mic.installed" label="麦克风选项" v-slot="{ close }">
      <button class="uninstall" :disabled="board.busy" type="button" @click="close(); uninstallMic()">卸载麦克风</button>
    </OverflowMenu>
    <button
      v-else-if="showMicButton"
      class="btn btn-accent"
      :disabled="board.busy || !keyboardOnline || board.mic.status === 'unsupported'"
      type="button"
      @click="installMic"
    >
      安装
    </button>
  </section>
</template>

<style scoped>
.device-card {
  display: flex;
  align-items: center;
  gap: 24px;
  min-height: 54px;
  padding: 10px 16px 10px 20px;
  border-radius: 16px;
  background: var(--surface-2);
}

.cell {
  display: flex;
  align-items: center;
  gap: 12px;
  min-width: 0;
}

/* The keyboard's line is the one that can grow long, so it takes what is left over. */
.cell-keyboard {
  flex: 1 1 0;
}

.cell-mic {
  flex: 0 1 auto;
  max-width: 53%;
  padding-left: 24px;
  border-left: 1px solid var(--border);
}

.device-card .btn {
  flex: none;
  margin-left: auto;
}

.keyboard-needs-room .mic-hint {
  display: none;
}

.keyboard-needs-room .cell-keyboard p,
.mic-needs-room .cell-mic p {
  white-space: normal;
  overflow-wrap: anywhere;
}

.uninstall { color: var(--danger); }

.led {
  flex: none;
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--text-3);
  transition: background 0.15s;
}

.led.on {
  background: var(--ok);
}

.text {
  flex: 1;
  min-width: 0;
}

h2 {
  margin: 0;
  font-size: 14px;
  font-weight: 600;
  line-height: 1.35;
}

p {
  margin: 1px 0 0;
  font-size: 11.5px;
  color: var(--text-2);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
</style>
