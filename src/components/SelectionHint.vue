<script setup lang="ts">
import SelectionDiagrams from "./SelectionDiagrams.vue"
defineProps<{ hold: boolean; canHold: boolean; chord?: boolean }>()
const emit = defineEmits<{ 'update:hold': [value: boolean] }>()
</script>

<template>
  <section class="sheet-group">
    <div class="sheet-segment" role="group" aria-label="选择方式">
      <button class="sheet-segment-btn" type="button" :class="{ active: !hold }" :aria-pressed="!hold" @click="emit('update:hold', false)">选择开关</button>
      <button class="sheet-segment-btn" type="button" :class="{ active: hold }" :aria-pressed="hold" :disabled="!canHold" @click="emit('update:hold', true)">按住选择</button>
    </div>
    <p v-if="!canHold" class="sheet-hint">「按住选择」需要用实体按键或旋钮按下作为触发键。</p>
    <p v-if="hold && canHold" class="sheet-hint">
      {{ chord ? '按下组合中最后一个键时开始选择，松开这个键时结束。' : '按下即开始选择，松开结束并保留选区。' }}
      如果选择开关已开启，松手后仍可继续选择。
    </p>
    <p v-else-if="!hold" class="sheet-hint">触发一次开始选择，再次触发结束并保留选区。</p>
    <p class="sheet-hint">菜单栏显示「选择中」时，ReAI 键盘上的方向键会扩展或收缩选区。旋钮需另行映射为方向键。</p>
    <p class="sheet-hint">切换拨杆档位、更改映射或断开连接会关闭选择。</p>
    <SelectionDiagrams :hold="hold" :can-hold="canHold" />
  </section>
</template>

<style scoped>
.sheet-hint { margin-top: 10px; }
.sheet-segment-btn:disabled { opacity: 0.45; cursor: not-allowed; }
</style>
