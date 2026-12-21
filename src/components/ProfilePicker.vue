<script setup lang="ts">
/**
 * Which profile the home page edits. Shown once there is a custom profile;
 * the default rules are always there to go back to, and a new profile and the
 * management of all of them are one step away. The menu bar says which profile
 * the keyboard is actually going by, which follows the app in front.
 *
 * A profile is named in its color — a dot by its name, and the button itself
 * washed in it while that profile is edited — as the edge of the keyboard is,
 * so that a profile is being edited is seen without reading which one.
 */
import { computed } from 'vue'
import Icon from './Icon.vue'
import OverflowMenu from './OverflowMenu.vue'
import { editingId, editingName, editingProfile, profileColor, profiles, selectProfile } from '../stores/rules'
import { openEditor, profileEditor } from '../stores/editor'

/** What marks the profile being edited: its color; nothing for the default rules. */
const tone = computed(() => (editingProfile.value ? { 'is-profile': true, [`profile-${profileColor(editingProfile.value)}`]: true } : {}))

function pick(id: string | null, close: () => void) {
  close()
  selectProfile(id)
}

function manage(create: boolean, event: MouseEvent, close: () => void) {
  close()
  void openEditor(profileEditor(create), event.currentTarget)
}
</script>

<template>
  <OverflowMenu class="profile-picker" :class="tone" label="应用方案">
    <template #trigger>
      <i v-if="editingProfile" class="profile-dot" aria-hidden="true" />
      <span class="profile-name" :title="`正在编辑的方案：${editingName}`">{{ editingName }}</span>
      <Icon name="chevron" :size="14" class="chevron" />
    </template>
    <template #default="{ close }">
      <button type="button" class="menu-item" :class="{ 'is-current': editingId === null }" @click="pick(null, close)">
        <span class="check" aria-hidden="true">✓</span><i class="profile-dot is-none" aria-hidden="true" /><span class="name">默认方案</span>
      </button>
      <hr v-if="profiles.length > 0" />
      <button
        v-for="profile in profiles"
        :key="profile.id"
        type="button"
        class="menu-item"
        :class="[{ 'is-current': editingId === profile.id }, `profile-${profileColor(profile)}`]"
        :aria-checked="editingId === profile.id"
        role="menuitemradio"
        @click="pick(profile.id, close)"
      >
        <span class="check" aria-hidden="true">✓</span><i class="profile-dot" aria-hidden="true" /><span class="name">{{ profile.name }}</span>
      </button>
      <hr />
      <button type="button" class="menu-item" @click="manage(true, $event, close)"><span class="check is-mark" aria-hidden="true">＋</span>新建方案…</button>
      <button type="button" class="menu-item" @click="manage(false, $event, close)"><span class="check" aria-hidden="true" />管理应用方案…</button>
    </template>
  </OverflowMenu>
</template>

<style scoped>
/*
 * The trigger says what is being edited, where the other menu says only "···".
 * Its colors are variables of the menu, so that a profile's are put in their
 * place (below).
 */
.profile-picker {
  --wash: var(--surface);
  --wash-hover: var(--surface-3);
  --edge: var(--border-strong);
  --edge-hover: var(--border-strong);
  --ink: var(--text);
}

.profile-picker :deep(summary) {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  width: auto;
  max-width: 172px;
  height: 30px;
  padding: 0 9px;
  border: 1px solid var(--edge);
  border-radius: 9px;
  background: var(--wash);
  color: var(--ink);
  font-size: 12px;
  font-weight: 500;
  line-height: 1;
  white-space: nowrap;
}

.profile-picker :deep(summary:hover),
.profile-picker :deep([open]) summary {
  border-color: var(--edge-hover);
  background: var(--wash-hover);
}

.profile-picker :deep(summary:focus-visible) {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

/* A profile: washed in its color, as the edge of the keyboard is while it is edited. */
.profile-picker.is-profile {
  --wash: var(--profile-soft);
  --wash-hover: var(--profile-soft);
  --edge: var(--profile-line);
  --edge-hover: var(--profile-color);
  --ink: var(--profile-text);
}

.profile-name,
.name {
  overflow: hidden;
  text-overflow: ellipsis;
}

.name {
  max-width: 260px;
}

.chevron {
  color: var(--text-2);
  transform: rotate(90deg);
}

/*
 * Tick, dot, name, in a row with a little air between them. The menu's
 * buttons are laid out as plain blocks (`OverflowMenu.vue`), which would
 * otherwise win over this: hence the menu in the selector.
 */
.overflow-options .menu-item {
  display: flex;
  align-items: center;
  gap: 4px;
}

/* The dot stands a little apart from the name it marks, as on the profile's badge (`ProfileBadge.vue`). */
.menu-item .profile-dot {
  margin-right: 4px;
}

/* Room for the mark of the one being edited, there or not, so the names line up. */
.check {
  flex: none;
  width: 14px;
  color: var(--accent-text);
  font-weight: 700;
  text-align: center;
  visibility: hidden;
}

/* The one being edited is named in its own color, as it is on the button, tick and all. */
.is-current {
  color: var(--profile-text, var(--accent-text));
}

.is-current .check {
  visibility: visible;
  color: inherit;
}

.is-mark {
  visibility: visible;
}
</style>
