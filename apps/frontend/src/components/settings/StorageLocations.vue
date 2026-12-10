<script setup lang="ts">
import { ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useConnectionStore } from "@/stores/connection";
import { desktopAction, type DesktopStoragePaths } from "@/transport/tauri";

const { t } = useI18n();
const connection = useConnectionStore();
const paths = ref<DesktopStoragePaths | null>(null);
const loading = ref(false);
const failed = ref(false);
let generation = 0;

async function loadPaths(): Promise<void> {
  const current = ++generation;
  paths.value = null;
  failed.value = false;
  loading.value = false;
  if (!connection.isLocalIpc || !connection.desktopFeatures?.storagePaths) return;
  loading.value = true;
  try {
    const result = await desktopAction({ operation: "storagePaths" });
    if (current === generation) paths.value = result;
  } catch {
    if (current === generation) failed.value = true;
  } finally {
    if (current === generation) loading.value = false;
  }
}

watch(
  () => [connection.scopeKey, connection.isLocalIpc, connection.desktopFeatures?.storagePaths],
  () => { void loadPaths(); },
  { immediate: true },
);
</script>

<template>
  <aside class="storage-locations panel-subtle panel-body stack" :aria-label="t('welcome.storageLocationsTitle')" :aria-busy="loading">
    <strong class="text-sm">{{ t("welcome.storageLocationsTitle") }}</strong>
    <p class="text-sm text-secondary">{{ t("welcome.storageLocationsHelp") }}</p>
    <p v-if="loading" role="status" class="text-sm text-secondary">{{ t("welcome.storageLocationsLoading") }}</p>
    <dl v-else-if="paths" class="storage-paths">
      <div>
        <dt>{{ t("welcome.activeDataLocation") }}</dt>
        <dd class="mono" data-storage-path="dataRoot">{{ paths.dataRoot }}</dd>
      </div>
      <div>
        <dt>{{ t("welcome.defaultRuntimeLocation") }}</dt>
        <dd class="mono" data-storage-path="runtimeRoot">{{ paths.runtimeRoot }}</dd>
      </div>
      <div>
        <dt>{{ t("welcome.defaultProjectLocation") }}</dt>
        <dd class="mono" data-storage-path="projectRoot">{{ paths.projectRoot }}</dd>
      </div>
    </dl>
    <div v-else class="stack" role="status">
      <p class="text-sm text-secondary">{{ t(failed ? "welcome.storageLocationsFailed" : "welcome.storageLocationsUnavailable") }}</p>
      <button v-if="failed" type="button" class="btn btn-sm" @click="loadPaths">{{ t("actions.retry") }}</button>
    </div>
    <p class="text-xs text-secondary">{{ t("welcome.pathPreferencesHelp") }}</p>
    <p class="text-xs text-secondary">{{ t("welcome.runtimePathLimit") }}</p>
  </aside>
</template>

<style scoped>
.storage-locations {
  min-width: 0;
}
.storage-locations p {
  margin: 0;
}
.storage-paths {
  display: grid;
  gap: 12px;
  margin: 0;
  font-size: 12px;
}
.storage-paths dt {
  color: var(--text-secondary);
}
.storage-paths dd {
  margin: 4px 0 0;
  overflow-wrap: anywhere;
  user-select: text;
}
</style>
