<script setup lang="ts">
import type { Component } from "vue";
import { Inbox } from "lucide-vue-next";

withDefaults(
  defineProps<{
    title: string;
    description?: string | undefined;
    icon?: Component | undefined;
  }>(),
  {
    description: undefined,
    icon: undefined,
  },
);
</script>

<template>
  <div class="empty-state">
    <div class="empty-state-icon" aria-hidden="true">
      <component :is="icon ?? Inbox" :size="20" />
    </div>
    <h3 class="empty-state-title">{{ title }}</h3>
    <p v-if="description" class="empty-state-desc">{{ description }}</p>
    <div v-if="$slots.actions" class="row-wrap">
      <slot name="actions" />
    </div>
  </div>
</template>
