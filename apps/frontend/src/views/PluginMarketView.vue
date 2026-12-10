<script setup lang="ts">
import MarketBrowser from "@/components/market/MarketBrowser.vue";
import CapabilityGate from "@/components/ui/CapabilityGate.vue";
</script>

<template>
  <CapabilityGate capability="plugins.market">
    <MarketBrowser />
  </CapabilityGate>
</template>
