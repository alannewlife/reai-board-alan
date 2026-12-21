<script setup lang="ts">
import { onMounted, onUnmounted, ref } from 'vue'
import BindingEditor from './BindingEditor.vue'
import ChordManager from './ChordManager.vue'
import Icon from './Icon.vue'
import ProfileManager from './ProfileManager.vue'
import { answerConfirm, confirmState } from '../composables/useConfirm'
import { useSheetFocus } from '../composables/useSheetFocus'
import { board } from '../stores/board'
import { closeEditor, editor, isConfigurationWindow } from '../stores/editor'

const manager = ref<InstanceType<typeof ChordManager> | null>(null)
const panel = ref<HTMLElement | null>(null)
useSheetFocus(() => editor.value !== null, panel)

function onKeydown(event: KeyboardEvent) {
  if (event.defaultPrevented || event.key !== 'Escape') return
  event.preventDefault()
  if (confirmState.open) answerConfirm(false)
  else if (manager.value?.editing) manager.value.back()
  else closeEditor()
}

onMounted(() => window.addEventListener('keydown', onKeydown))
onUnmounted(() => window.removeEventListener('keydown', onKeydown))
</script>

<template>
  <Teleport to="body">
    <div v-if="editor || isConfigurationWindow" class="configuration" :class="{ 'is-native': isConfigurationWindow }">
      <div v-if="!isConfigurationWindow" class="configuration-scrim" @click="closeEditor" />
      <section
        ref="panel"
        class="sheet-panel"
        :class="{ 'is-manager': editor?.kind === 'chords', 'is-profiles': editor?.kind === 'profiles' }"
        role="dialog"
        aria-modal="true"
        :inert="confirmState.open"
        :aria-hidden="confirmState.open || undefined"
        :aria-label="editor?.kind === 'chords' ? '组合键管理' : editor?.kind === 'profiles' ? '应用方案' : '按键设置'"
        tabindex="-1"
      >
        <p v-if="board.conflict" class="configuration-warning" role="status">
          键盘被 {{ board.conflict.join('、') }} 占用。退出占用它的应用后会自动重连。
        </p>
        <BindingEditor v-if="editor?.kind === 'binding'" :index="editor.index" />
        <ChordManager ref="manager" v-else-if="editor?.kind === 'chords'" />
        <ProfileManager v-else-if="editor?.kind === 'profiles'" />
        <header v-else class="sheet-head">
          <h2 role="status">正在载入设置</h2>
          <button class="icon-btn" aria-label="关闭" type="button" @click="closeEditor"><Icon name="close" /></button>
        </header>
      </section>
    </div>
  </Teleport>
</template>

<style scoped>
.configuration-warning {
  flex: none;
  margin: 0;
  padding: 8px 20px;
  background: var(--accent-soft);
  color: var(--accent-text);
  font-size: 12px;
}
</style>
