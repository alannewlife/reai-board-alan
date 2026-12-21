<script setup lang="ts">
import { ref } from 'vue'
import Icon from './Icon.vue'
import ThemeToggle from './ThemeToggle.vue'
import { appVersion, isTauri } from '../device/tauri'

const about = ref<HTMLDialogElement | null>(null)
// The version in package.json until the app has said its own.
const version = ref(__PACKAGED_VERSION__)
if (isTauri()) appVersion().then((own) => { version.value = own }, () => {})
const builtAt = __BUILT_AT__
</script>

<template>
  <header class="titlebar" data-tauri-drag-region>
    <span class="title" data-tauri-drag-region>
      ReAI Board
      <span class="edition" data-tauri-drag-region>Alan Edition</span>
    </span>
    <div class="actions">
      <ThemeToggle />
      <button class="bar-btn" aria-label="关于 ReAI Board Alan Edition" title="关于 ReAI Board Alan Edition" type="button" @click="about?.showModal()">
        <Icon name="help" :size="20" />
      </button>
    </div>
  </header>
  <dialog ref="about" aria-label="关于 ReAI Board Alan Edition" @click.self="about?.close()">
    <section>
      <h2>ReAI Board</h2>
      <span class="edition">Alan Edition</span>
      <p>Designed by Alan</p>
      <p class="build">版本 {{ version }} · 构建于 {{ builtAt }}</p>
      <button class="btn" type="button" @click="about?.close()">关闭</button>
    </section>
  </dialog>
</template>

<style scoped>
.titlebar {
  position: relative;
  flex: none;
  display: flex;
  align-items: center;
  justify-content: flex-end;
  height: var(--titlebar-height);
  padding-inline: 24px;
}

.title,
.actions {
  /* Keep the macOS window buttons on the same centerline in src-tauri/src/lib.rs. */
  translate: 0 3px;
}

.title {
  display: flex;
  align-items: center;
  gap: 8px;
  position: absolute;
  left: 50%;
  transform: translateX(-50%);
  max-width: calc(100% - 192px);
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
  font-size: 14px;
  font-weight: 600;
  color: var(--text);
}

.edition {
  display: inline-block;
  border-radius: 5px;
  padding: 0 6px;
  color: var(--on-accent);
  background: var(--accent);
  font-size: 11px;
  font-weight: 600;
  line-height: 18px;
  letter-spacing: 0.1px;
}

dialog {
  margin: auto;
  border: 0;
  border-radius: 16px;
  background: var(--popup);
  color: var(--text);
  box-shadow: var(--shadow-float);
}
dialog::backdrop { background: var(--overlay); }
section { text-align: center; padding: 28px 56px; }
h2 { margin-bottom: 6px; font-size: 21px; font-weight: 600; }
p { margin: 16px 0 20px; font-size: 13px; color: var(--text-2); }
/* Under "Designed by Alan": which build this is. */
p.build { margin: -10px 0 20px; font-size: 12px; }

.actions {
  display: flex;
  gap: 8px;
}

/* One round button of the bar. Pressed, it gives a little. */
.bar-btn {
  position: relative;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 28px;
  height: 28px;
  padding: 0;
  border: 0;
  border-radius: 50%;
  background: transparent;
  color: var(--text-2);
  transition: background-color 0.15s, color 0.15s, scale 0.15s cubic-bezier(0.23, 1, 0.32, 1);
}

.bar-btn:hover {
  background: var(--surface-3);
  color: var(--text);
}

.bar-btn:active {
  scale: 0.96;
}

@media (prefers-reduced-motion: reduce) {
  .bar-btn {
    transition: none;
  }
}
</style>
