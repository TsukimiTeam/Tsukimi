<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { useRoute } from "vue-router";
import { useI18n } from "vue-i18n";
import type { FileList, FileReadResult } from "@tsukimi/types";
import { Folder, FileText, ArrowUp, Save, RefreshCw, Info } from "lucide-vue-next";
import CapabilityGate from "@/components/ui/CapabilityGate.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import UiSplitButton, { type SplitAction } from "@/components/ui/UiSplitButton.vue";
import UiTooltip from "@/components/ui/UiTooltip.vue";
import { useConnectionStore } from "@/stores/connection";
import { useWorkspaceStore } from "@/stores/workspace";
import { useToastStore } from "@/stores/toast";
import { formatShortId, newIdempotencyKey, utf8ByteLength } from "@/utils/format";

const route = useRoute();
const { t } = useI18n();
const connection = useConnectionStore();
const workspace = useWorkspaceStore();
const toast = useToastStore();

const instanceId = computed(() => String(route.params.id ?? ""));
const currentInstance = computed(() =>
  workspace.unifiedInstances.find((i) => i.id === instanceId.value) ?? null,
);
const isRunning = computed(() => currentInstance.value?.observedState === "running");
const canLifecycle = computed(() => connection.hasCapability("instance.lifecycle"));

const currentPath = ref(".");
const listing = ref<FileList["entries"]>([]);
const activeFilePath = ref<string | null>(null);
const loadedFile = ref<FileReadResult | null>(null);
const draftContent = ref("");
const loading = ref(false);
const saving = ref(false);
const error = ref<unknown>(null);

const isRemoteFilesMode = computed(
  () => connection.kind === "web-remote-https" && connection.hasCapability("remote.files"),
);
const canLocalFiles = computed(() => connection.hasCapability("instance.files"));
const byteLength = computed(() => utf8ByteLength(draftContent.value));
const overLimit = computed(() => byteLength.value > 8192);
const isDirty = computed(() => loadedFile.value !== null && draftContent.value !== loadedFile.value.content);

const saveDisabledReason = computed(() => {
  if (!isDirty.value) return t("config.noChangesTooltip");
  if (overLimit.value) return t("config.exceedsLimitTooltip");
  return undefined;
});

const fileSplitActions = computed<SplitAction[]>(() => [
  {
    id: "direct",
    label: t("actions.save"),
    description: isRunning.value ? t("adapters.disabledStopRequired") : t("files.saveFile"),
    disabled: isRunning.value,
    disabledReason: t("adapters.disabledStopRequired"),
  },
  {
    id: "stop",
    label: t("config.stopAndWrite"),
    description: t("config.stopAndWriteDesc"),
    disabled: !isRunning.value || !canLifecycle.value,
    disabledReason: !isRunning.value ? t("adapters.disabledRunningRequired") : t("capabilities.defaultUnsupported"),
  },
  {
    id: "restart",
    label: t("config.writeAndRestart"),
    description: t("config.writeAndRestartDesc"),
    disabled: !isRunning.value || !canLifecycle.value,
    disabledReason: !isRunning.value ? t("adapters.disabledRunningRequired") : t("capabilities.defaultUnsupported"),
  },
]);

async function listDir(targetPath: string): Promise<void> {
  if (!canLocalFiles.value && !isRemoteFilesMode.value) return;
  loading.value = true;
  error.value = null;
  try {
    if (isRemoteFilesMode.value) {
      const res = await connection
        .getClient()
        .listRemoteProjectDirectory(instanceId.value, { path: targetPath }, newIdempotencyKey());
      listing.value = res.listing.entries;
    } else {
      const res = await connection
        .getClient()
        .listInstanceFiles(instanceId.value, { path: targetPath, confirmed: true }, newIdempotencyKey());
      listing.value = res.entries;
    }
    currentPath.value = targetPath;
  } catch (err) {
    error.value = err;
  } finally {
    loading.value = false;
  }
}

function joinPath(base: string, name: string): string {
  return base === "." ? name : `${base}/${name}`;
}

function goUp(): void {
  if (currentPath.value === ".") return;
  const parts = currentPath.value.split("/");
  parts.pop();
  void listDir(parts.length > 0 ? parts.join("/") : ".");
}

async function openEntry(entry: FileList["entries"][number]): Promise<void> {
  const fullPath = joinPath(currentPath.value, entry.name);
  if (entry.kind === "directory") {
    await listDir(fullPath);
    return;
  }
  if (!canLocalFiles.value) return;
  loading.value = true;
  error.value = null;
  try {
    const res = await connection
      .getClient()
      .readInstanceFile(instanceId.value, { path: fullPath, confirmed: true }, newIdempotencyKey());
    activeFilePath.value = fullPath;
    loadedFile.value = res;
    draftContent.value = res.content;
  } catch (err) {
    error.value = err;
  } finally {
    loading.value = false;
  }
}

async function saveFile(mode: "direct" | "stop" | "restart"): Promise<void> {
  if (!activeFilePath.value || !loadedFile.value || overLimit.value || !isDirty.value || saving.value) return;
  saving.value = true;
  error.value = null;
  try {
    const client = connection.getClient();
    const shouldStop = (mode === "stop" || mode === "restart") && isRunning.value && canLifecycle.value;
    if (shouldStop) {
      const stopAccepted = await client.stopInstance(instanceId.value, { confirmed: true }, newIdempotencyKey());
      const stopDone = await workspace.followTask(stopAccepted.taskId);
      if (stopDone.state !== "succeeded") {
        throw stopDone.error ?? new Error(t("taskKinds.instance_stop"));
      }
    }

    const res = await client.writeInstanceFile(
      instanceId.value,
      {
        path: activeFilePath.value,
        confirmed: true,
        content: draftContent.value,
        expectedSha256: loadedFile.value.sha256,
      },
      newIdempotencyKey(),
    );
    loadedFile.value = { content: draftContent.value, sha256: res.sha256 };

    if (mode === "restart" && canLifecycle.value) {
      const startAccepted = await client.startInstance(instanceId.value, { confirmed: true }, newIdempotencyKey());
      await workspace.followTask(startAccepted.taskId);
      toast.push("ok", t("config.writeAndRestart"), activeFilePath.value);
    } else {
      toast.push("ok", t("actions.save"), activeFilePath.value);
    }
  } catch (err) {
    error.value = err;
  } finally {
    saving.value = false;
  }
}

watch(instanceId, () => {
  activeFilePath.value = null;
  loadedFile.value = null;
  void listDir(".");
});

onMounted(() => {
  void listDir(".");
});
</script>

<template>
  <div class="page-shell">
    <header class="page-header">
      <div class="page-header-main">
        <h2 class="page-title">{{ t("files.title") }}</h2>
        <p class="page-subtitle">{{ t("files.subtitle") }}</p>
      </div>
      <div class="page-actions">
        <button type="button" class="btn btn-sm" :disabled="loading" @click="listDir(currentPath)">
          <RefreshCw :size="13" :class="{ spin: loading }" aria-hidden="true" />
          {{ t("actions.refresh") }}
        </button>
      </div>
    </header>

    <ErrorBanner v-if="error" :error="error" />

    <div v-if="isRemoteFilesMode" class="banner banner-info">
      <Info :size="16" class="banner-icon" aria-hidden="true" />
      <div class="banner-body">
        <span class="banner-text">{{ t("files.remoteReadOnlyNote") }}</span>
      </div>
    </div>

    <CapabilityGate :capability="isRemoteFilesMode ? 'remote.files' : 'instance.files'">
      <div class="grid-2">
        <section class="panel">
          <div class="panel-header">
            <div class="row">
              <UiTooltip :text="currentPath === '.' ? t('files.currentPath') : undefined">
                <button type="button" class="btn btn-sm" :disabled="currentPath === '.'" @click="goUp">
                  <ArrowUp :size="13" aria-hidden="true" />
                  {{ t("files.upDir") }}
                </button>
              </UiTooltip>
              <code class="text-xs mono">{{ currentPath }}</code>
            </div>
          </div>
          <div class="table-wrap">
            <table class="data-table">
              <thead>
                <tr>
                  <th>{{ t("common.name") }}</th>
                  <th>{{ t("common.type") }}</th>
                </tr>
              </thead>
              <tbody>
                <tr v-if="listing.length === 0">
                  <td colspan="2" class="text-muted text-sm">{{ t("common.none") }}</td>
                </tr>
                <tr
                  v-for="entry in listing"
                  :key="entry.name"
                  style="cursor: pointer"
                  @click="openEntry(entry)"
                >
                  <td class="row">
                    <Folder v-if="entry.kind === 'directory'" :size="15" class="text-muted" aria-hidden="true" />
                    <FileText v-else :size="15" class="text-muted" aria-hidden="true" />
                    <span class="mono text-sm">{{ entry.name }}</span>
                  </td>
                  <td><span class="badge">{{ entry.kind }}</span></td>
                </tr>
              </tbody>
            </table>
          </div>
        </section>

        <section v-if="canLocalFiles" class="panel panel-body stack">
          <template v-if="activeFilePath && loadedFile">
            <div class="row-between">
              <code class="text-sm mono" style="font-weight: 600">{{ activeFilePath }}</code>
              <span class="text-xs text-muted mono">
                {{ t("files.shaLabel") }}: {{ formatShortId(loadedFile.sha256, 12) }}
              </span>
            </div>
            <textarea
              v-model="draftContent"
              class="textarea textarea-code"
              style="min-height: 320px"
              spellcheck="false"
            />
            <div class="row-between">
              <span class="text-xs mono" :class="overLimit ? 'text-danger' : 'text-muted'">
                {{ byteLength }} / 8192 UTF-8 bytes
              </span>
              <UiSplitButton
                :label="saving ? t('actions.saving') : isRunning ? t('config.stopAndWrite') : t('actions.save')"
                size="sm"
                :disabled="!isDirty || overLimit"
                :disabled-reason="saveDisabledReason"
                :loading="saving"
                :actions="fileSplitActions"
                @click="saveFile(isRunning ? 'stop' : 'direct')"
                @action="(id) => saveFile(id as 'direct' | 'stop' | 'restart')"
              >
                <template #icon>
                  <Save :size="13" aria-hidden="true" />
                </template>
              </UiSplitButton>
            </div>
          </template>
          <div v-else class="empty-state">
            <p class="text-sm text-muted">{{ t("config.noFileLoadedTooltip") }}</p>
          </div>
        </section>
      </div>
    </CapabilityGate>
  </div>
</template>
