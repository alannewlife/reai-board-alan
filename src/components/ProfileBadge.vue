<script setup lang="ts">
/**
 * Which application profile a sheet edits, in that profile's color — the same
 * as on the home page, where its name and the edge of the keyboard are — so
 * that it is seen, at a glance and the whole time, whose settings these are.
 * The default rules have no color: theirs is gray, with a ring for a dot, as
 * in the legend; so is what no profile has a say in. `note` says which.
 */
import { computed } from 'vue'
import type { Profile } from '../device/protocol'
import { profileColor } from '../stores/rules'

const props = defineProps<{
  /** The profile being edited; `null` for the default rules, or for what is every profile's alike. */
  profile: Profile | null
  /** What is said in its place then. */
  note: string
}>()

const tone = computed(() => (props.profile ? `profile-${profileColor(props.profile)}` : null))
</script>

<template>
  <span v-if="profile" class="badge" :class="tone" :title="`正在编辑的方案：${profile.name}`">
    <i class="profile-dot" aria-hidden="true" /><span class="name">{{ profile.name }}</span>
  </span>
  <span v-else class="badge is-neutral">
    <i class="profile-dot is-none" aria-hidden="true" /><span class="name">{{ note }}</span>
  </span>
</template>

<style scoped>
/* As the chip of a kind of binding, in the profile's color. */
.badge {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  max-width: 200px;
  height: 22px;
  padding: 0 9px 0 7px;
  border: 1px solid var(--profile-line);
  border-radius: 7px;
  background: var(--profile-soft);
  color: var(--profile-text);
  font-size: 12px;
  font-weight: 600;
  line-height: 1;
  white-space: nowrap;
}

.badge.is-neutral {
  border-color: var(--border-strong);
  background: var(--surface-2);
  color: var(--text-2);
  font-weight: 500;
}

/* A name as long as the person made it is cut short, not the title. */
.name {
  overflow: hidden;
  text-overflow: ellipsis;
}
</style>
