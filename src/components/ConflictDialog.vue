<script setup lang="ts">
import { computed } from 'vue'
import { isTauri } from '@tauri-apps/api/core'
import { board, retryAfterConflict } from '../stores/board'
import { quitApp } from '../device/tauri'

const names = computed(() => board.conflict?.join('、') ?? '')
</script>

<template>
  <Teleport to="body">
    <Transition name="fade">
      <div v-if="board.conflict" class="root">
        <div class="scrim" />
        <section class="dialog popup" role="alertdialog" aria-labelledby="conflict-title">
          <h2 id="conflict-title">其他键盘应用正在运行</h2>
          <p>
            <strong>{{ names }}</strong> 正在运行。两个键盘应用不能同时使用键盘，本应用先不连接。
          </p>
          <p>请先退出 {{ names }}，再点“重试”；它退出后也会自动连上。</p>
          <div class="actions">
            <button class="btn btn-primary" type="button" @click="retryAfterConflict">重试</button>
            <button v-if="isTauri()" class="btn" type="button" @click="quitApp">退出本应用</button>
          </div>
        </section>
      </div>
    </Transition>
  </Teleport>
</template>

<style scoped>
.root {
  position: fixed;
  inset: 0;
  z-index: 60;
  display: flex;
  align-items: center;
  justify-content: center;
}

.scrim {
  position: absolute;
  inset: 0;
  background: var(--overlay);
}

.dialog {
  position: relative;
  width: 420px;
  padding: 24px 24px 20px;
  border-radius: 16px;
  background: var(--popup);
  box-shadow: var(--shadow-float);
}

h2 {
  margin: 0 0 12px;
  font-size: 17px;
  font-weight: 700;
}

p {
  margin: 0 0 6px;
  font-size: 13px;
  color: var(--text-2);
}

strong {
  color: var(--text);
  font-weight: 600;
}

.actions {
  display: flex;
  justify-content: flex-end;
  gap: 10px;
  margin-top: 18px;
}

.fade-enter-active,
.fade-leave-active {
  transition: opacity 0.15s ease;
}

.fade-enter-from,
.fade-leave-to {
  opacity: 0;
}
</style>
