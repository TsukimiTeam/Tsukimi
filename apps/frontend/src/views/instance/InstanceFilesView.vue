<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { useRoute } from "vue-router";
import { useI18n } from "vue-i18n";
import type { FileList, FileReadResult } from "@tsukimi/types";
import { Folder, FileText, ArrowUp, Save, RefreshCw, Info } from "lucide-vue-next";
import CapabilityGate from "@/components/ui/CapabilityGate.vue";
import ConfirmModal from "@/components/ui/ConfirmModal.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import { useConnectionStore } from "@/stores/connection";
import { useToastStore } from "@/stores/toast";
import { formatShortId, newIdempotencyKey, utf8ByteLength } from "@/utils/format";

const route = useRoute();
const { t } = useI18n();
const connection = useConnectionStore();
const toast = useToastStore();

const instanceId = computed(() => String(route.params.id ?? ""));
const currentPath = ref(".");
const listing = ref<FileList["entries"]>([]);
const activeFilePath = ref<string | null>(null);
const loadedFile = ref<FileReadResult | null>(null);
const draftContent = ref("");
const loading = ref(false);
const saving = ref(false);
const showSaveConfirm = ref(false);
const error = ref<unknown>(null);

const isRemoteFilesMode = computed(
  () => connection.kind === "web-remote-https" && connection.hasCapability("remote.files"),
);
const canLocalFiles = computed(() => connection.hasCapability("instance.files"));
const byteLength = computed(() => utf8ByteLength(draftContent.value));
const overLimit = computed(() => byteLength.value > 8192);
const isDirty = computed(() => loadedFile.value !== null && draftContent.value !== loadedFile.value.content);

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

async function confirmSave(): Promise<void> {
  if (!activeFilePath.value || !loadedFile.value || overLimit.value) return;
  saving.value = true;
  error.value = null;
  try {
    const res = await connection.getClient().writeInstanceFile(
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
    showSaveConfirm.value = false;
    toast.push("ok", t("files.saveFile"), activeFilePath.value);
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
          <RefreshCw :size="13" aria-hidden="true" />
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
              <button type="button" class="btn btn-sm" :disabled="currentPath === '.'" @click="goUp">
                <ArrowUp :size="13" aria-hidden="true" />
                {{ t("files.upDir") }}
              </button>
              <code class="text-xs mono">{{ currentPath }}</code>
            </div>
          </div>
          <div class="table-wrap">
            <table class="data-table">
              <thead>
                <tr>
                  <th>Name</th>
                  <th>Kind</th>
                </tr>
              </thead>
              <tbody>
                <tr v-if="listing.length === 0">
                  <td colspan="2" class="text-muted text-sm">Empty directory</td>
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
              <button
                type="button"
                class="btn btn-primary btn-sm"
                :disabled="!isDirty || overLimit || saving"
                @click="showSaveConfirm = true"
              >
                <Save :size="13" aria-hidden="true" />
                {{ t("files.saveFile") }}
              </button>
            </div>
          </template>
          <div v-else class="empty-state">
            <p class="text-sm text-muted">Select a text file from the directory to view or edit.</p>
          </div>
        </section>
      </div>
    </CapabilityGate>

    <ConfirmModal
      :open="showSaveConfirm"
      :title="t('files.saveFile')"
      :scope="activeFilePath ?? undefined"
      :impact="'Requires stopped instance; uses SHA-256 compare-and-swap to prevent overwriting concurrent changes.'"
      danger
      :loading="saving"
      @close="showSaveConfirm = false"
      @confirm="confirmSave"
    />
  </div>
</template>
