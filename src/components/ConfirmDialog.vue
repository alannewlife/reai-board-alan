<script setup lang="ts">
import { ref } from 'vue'
import { answerConfirm, confirmState } from '../composables/useConfirm'
import { useSheetFocus } from '../composables/useSheetFocus'

const dialog = ref<HTMLElement | null>(null)
useSheetFocus(() => confirmState.open, dialog)

function onEscape(event: KeyboardEvent) {
  if (!confirmState.open) return
  event.stopPropagation()
  answerConfirm(false)
}
</script>

<template>
  <Teleport to="body">
    <Transition name="fade">
      <div v-if="confirmState.open" class="root">
        <div class="scrim" @click="answerConfirm(false)" />
        <section ref="dialog" class="dialog popup" role="alertdialog" aria-modal="true" tabindex="-1" :aria-label="confirmState.request.title" @keydown.esc="onEscape">
          <h2>{{ confirmState.request.title }}</h2>
          <p>{{ confirmState.request.body }}</p>
          <div class="actions">
            <button class="btn" type="button" @click="answerConfirm(false)">{{ confirmState.request.cancelText }}</button>
            <button class="btn btn-primary" :class="{ 'is-danger': confirmState.request.danger }" type="button" @click="answerConfirm(true)">
              {{ confirmState.request.okText }}
            </button>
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
  z-index: 70;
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
  width: 400px;
  padding: 24px 24px 20px;
  border-radius: 16px;
  background: var(--popup);
  box-shadow: var(--shadow-float);
}

h2 {
  margin: 0 0 10px;
  font-size: 17px;
  font-weight: 700;
}

p {
  margin: 0;
  font-size: 13px;
  color: var(--text-2);
}

.actions {
  display: flex;
  justify-content: flex-end;
  gap: 10px;
  margin-top: 20px;
}

.is-danger {
  background: var(--danger);
}

.is-danger:hover:not(:disabled) {
  background: var(--danger);
  filter: brightness(0.94);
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
