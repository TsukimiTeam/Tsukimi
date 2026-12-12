<script setup lang="ts">
import { ref } from "vue";
import { useI18n } from "vue-i18n";
import { FolderOpen } from "lucide-vue-next";
import { desktopAction } from "@/transport/tauri";
import { useConnectionStore } from "@/stores/connection";
import { useToastStore } from "@/stores/toast";

const props = defineProps<{ kind?: "directory" | "file"; label?: string }>();
const emit = defineEmits<{ selected: [path: string] }>();
const { t } = useI18n();
const connection = useConnectionStore();
const toast = useToastStore();
const picking = ref(false);

async function choose(): Promise<void> {
  picking.value = true;
  try {
    const path = await desktopAction({ operation: props.kind === "file" ? "pickFile" : "pickDirectory" });
    if (path !== null) emit("selected", path);
  } catch {
    toast.push("danger", t("desktop.operationFailed"));
  } finally {
    picking.value = false;
  }
}
</script>

<template>
  <button v-if="connection.isLocalIpc && connection.desktopFeatures?.nativeDialogs" type="button" class="btn btn-sm" :disabled="picking" @click="choose">
    <FolderOpen :size="14" aria-hidden="true" />
    {{ label ?? t(kind === "file" ? "desktop.chooseFile" : "desktop.chooseDirectory") }}
  </button>
</template>
