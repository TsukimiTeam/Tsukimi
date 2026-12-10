<script setup lang="ts">
import { useConnectionStore } from "@/stores/connection";
withDefaults(defineProps<{ depth?: number }>(), { depth: 0 });
const connection = useConnectionStore();
</script>

<template>
  <RouterView v-slot="{ Component, route }">
    <Transition name="page" mode="out-in">
      <div
        :key="`${connection.scopeKey}:${route.matched[depth]?.path ?? route.path}:${String(route.params.id ?? '')}:${String(route.params.hostId ?? '')}`"
        class="route-viewport"
      >
        <component :is="Component" />
      </div>
    </Transition>
  </RouterView>
</template>
