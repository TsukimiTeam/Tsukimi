<script setup lang="ts">
import { computed, onMounted, ref, shallowRef, watch } from "vue";
import { useRoute } from "vue-router";
import { useI18n } from "vue-i18n";
import type {
  InstanceSnapshotReceipt,
  SqliteBackupManifest,
  SqliteDatabaseScan,
  SqliteRestorePreview,
  Task,
} from "@tsukimi/types";
import { Archive, ShieldAlert, Plus, RotateCcw, RefreshCw } from "lucide-vue-next";
import StatusBadge from "@/components/ui/StatusBadge.vue";
import CapabilityGate from "@/components/ui/CapabilityGate.vue";
import ConfirmModal from "@/components/ui/ConfirmModal.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import TaskProgressCard from "@/components/ui/TaskProgressCard.vue";
import { useConnectionStore } from "@/stores/connection";
import { useWorkspaceStore } from "@/stores/workspace";
import { useToastStore } from "@/stores/toast";
import { formatBytes, formatShortId, formatTimestamp, newIdempotencyKey } from "@/utils/format";

const route = useRoute();
const { t, locale } = useI18n();
const connection = useConnectionStore();
const workspace = useWorkspaceStore();
const toast = useToastStore();

const routeInstanceId = computed(() => (typeof route.params.id === "string" ? route.params.id : null));
const selectedInstanceId = ref(routeInstanceId.value ?? "");
const effectiveInstanceId = computed(() => routeInstanceId.value ?? selectedInstanceId.value);

const backups = ref<SqliteBackupManifest[]>([]);
const snapshots = ref<InstanceSnapshotReceipt[]>([]);
const snapshotSelection = ref<{ instanceId: string; receipt?: InstanceSnapshotReceipt } | null>(null);
const restoredName = ref("");
const sqliteDbs = ref<SqliteDatabaseScan["items"]>([]);
const sourcePath = ref("");
const restoreTargetPath = ref("");
const restorePreview = ref<SqliteRestorePreview | null>(null);
const lastTask = shallowRef<Task | null>(null);
const loading = ref(false);
const busy = ref(false);
const showCreateModal = ref(false);
const showRestoreModal = ref(false);
const error = ref<unknown>(null);

async function loadSnapshots(instanceId: string): Promise<void> {
  if (!instanceId || !connection.hasCapability("backups.instance")) return;
  const list = await connection.getClient().listInstanceSnapshots(instanceId, { confirmedSensitive: true }, newIdempotencyKey());
  if (effectiveInstanceId.value === instanceId) snapshots.value = list.items;
}

async function refreshBackups(): Promise<void> {
  const instanceId = effectiveInstanceId.value;
  if (!instanceId) return;
  await loadBackups();
  try {
    loading.value = true;
    await loadSnapshots(instanceId);
  } catch (err) {
    error.value = err;
  } finally {
    loading.value = false;
  }
}

async function confirmSnapshot(): Promise<void> {
  const review = snapshotSelection.value;
  if (!review || review.instanceId !== effectiveInstanceId.value) return;
  const client = connection.getClient();
  busy.value = true;
  error.value = null;
  try {
    const accepted = review.receipt
      ? await client.restoreInstanceSnapshot(review.instanceId, {
          backupId: review.receipt.backupId,
          sha256: review.receipt.sha256,
          name: restoredName.value.trim(),
          confirmed: true,
          confirmedSensitive: true,
        }, newIdempotencyKey())
      : await client.createInstanceSnapshot(review.instanceId, {
          confirmed: true,
          confirmedSensitive: true,
          confirmedOffline: true,
        }, newIdempotencyKey());
    snapshotSelection.value = null;
    const finished = await workspace.followTask(accepted.taskId, { onProgress: (task) => { lastTask.value = task; } });
    if (finished.state === "succeeded") {
      toast.push("ok", t(review.receipt ? "backups.instanceRestored" : "backups.instanceSaved"));
      if (!review.receipt) await loadSnapshots(review.instanceId);
    } else if (finished.error) {
      error.value = finished.error;
    }
  } catch (err) {
    error.value = err;
  } finally {
    busy.value = false;
  }
}

async function loadBackups(): Promise<void> {
  if (!effectiveInstanceId.value || !connection.hasCapability("backups.sqlite")) return;
  loading.value = true;
  error.value = null;
  const client = connection.getClient();
  try {
    const [list, scan] = await Promise.all([
      client.listInstanceSqliteBackups(
        effectiveInstanceId.value,
        { confirmedSensitive: true },
        newIdempotencyKey(),
      ),
      connection.hasCapability("database.sqlite")
        ? client.scanInstanceSqlite(
            effectiveInstanceId.value,
            { confirmedSensitive: true },
            newIdempotencyKey(),
          )
        : Promise.resolve({ items: [], limited: false }),
    ]);
    backups.value = list.items;
    sqliteDbs.value = scan.items;
    if (!sourcePath.value && scan.items[0]) {
      sourcePath.value = scan.items[0].path;
    }
  } catch (err) {
    error.value = err;
  } finally {
    loading.value = false;
  }
}

async function confirmCreateBackup(): Promise<void> {
  if (!effectiveInstanceId.value || !sourcePath.value.trim()) return;
  busy.value = true;
  error.value = null;
  try {
    const accepted = await connection.getClient().createInstanceSqliteBackup(
      effectiveInstanceId.value,
      { path: sourcePath.value.trim(), confirmed: true, confirmedSensitive: true },
      newIdempotencyKey(),
    );
    showCreateModal.value = false;
    const finished = await workspace.followTask(accepted.taskId, {
      onProgress: (tk) => {
        lastTask.value = tk;
      },
    });
    if (finished.state === "succeeded") {
      toast.push("ok", t("taskKinds.instance.sqliteBackup"));
      await loadBackups();
    } else if (finished.error) {
      error.value = finished.error;
    }
  } catch (err) {
    error.value = err;
  } finally {
    busy.value = false;
  }
}

async function runRestorePreview(manifest: SqliteBackupManifest): Promise<void> {
  if (!effectiveInstanceId.value) return;
  const suggestedTarget = restoreTargetPath.value.trim() || `${manifest.sourcePath}.restored.sqlite`;
  restoreTargetPath.value = suggestedTarget;
  loading.value = true;
  error.value = null;
  try {
    restorePreview.value = await connection.getClient().previewInstanceSqliteRestore(
      effectiveInstanceId.value,
      {
        backupId: manifest.backupId,
        targetPath: suggestedTarget,
        confirmedSensitive: true,
      },
      newIdempotencyKey(),
    );
  } catch (err) {
    error.value = err;
  } finally {
    loading.value = false;
  }
}

async function confirmRestore(): Promise<void> {
  if (!effectiveInstanceId.value || !restorePreview.value) return;
  busy.value = true;
  error.value = null;
  try {
    const accepted = await connection.getClient().restoreInstanceSqliteBackup(
      effectiveInstanceId.value,
      {
        backupId: restorePreview.value.backupId,
        targetPath: restorePreview.value.targetPath,
        revision: restorePreview.value.revision,
        confirmed: true,
        confirmedSensitive: true,
      },
      newIdempotencyKey(),
    );
    showRestoreModal.value = false;
    restorePreview.value = null;
    const finished = await workspace.followTask(accepted.taskId, {
      onProgress: (tk) => {
        lastTask.value = tk;
      },
    });
    if (finished.state === "succeeded") {
      toast.push("ok", t("taskKinds.instance.sqliteRestore"));
    } else if (finished.error) {
      error.value = finished.error;
    }
  } catch (err) {
    error.value = err;
  } finally {
    busy.value = false;
  }
}

watch(effectiveInstanceId, () => {
  backups.value = [];
  snapshots.value = [];
  snapshotSelection.value = null;
  restorePreview.value = null;
});

onMounted(() => {
  if (!selectedInstanceId.value && workspace.unifiedInstances[0]) {
    selectedInstanceId.value = workspace.unifiedInstances[0].id;
  }
});
</script>

<template>
  <div class="page-shell">
    <header class="page-header">
      <div class="page-header-main">
        <h1 class="page-title">{{ t("backups.title") }}</h1>
        <p class="page-subtitle">{{ t("backups.subtitle") }}</p>
      </div>
      <div class="page-actions">
        <select
          v-if="!routeInstanceId"
          v-model="selectedInstanceId"
          class="select"
          style="width: 220px"
          :aria-label="t('actions.selectInstance')"
        >
          <option value="">— {{ t("actions.selectInstance") }} —</option>
          <option v-for="inst in workspace.unifiedInstances" :key="inst.id" :value="inst.id">
            {{ inst.name }}
          </option>
        </select>
        <button
          type="button"
          class="btn"
          :disabled="!effectiveInstanceId || loading || busy"
          @click="refreshBackups"
        >
          <RefreshCw :size="14" aria-hidden="true" />
          {{ t("actions.scan") }}
        </button>
      </div>
    </header>

    <div class="banner banner-warn">
      <ShieldAlert :size="16" class="banner-icon" aria-hidden="true" />
      <div class="banner-body">
        <span class="banner-text">{{ t("backups.sensitiveNotice") }}</span>
      </div>
    </div>

    <ErrorBanner v-if="error" :error="error" />
    <TaskProgressCard v-if="lastTask" :task="lastTask" compact />

    <CapabilityGate capability="backups.instance">
      <div class="panel panel-body stack">
        <h2 class="panel-title">{{ t("backups.instanceTitle") }}</h2>
        <p class="text-muted text-sm">{{ t("backups.instanceScope") }}</p>
        <div>
          <button
            type="button"
            class="btn btn-primary"
            :disabled="!effectiveInstanceId || busy"
            @click="snapshotSelection = { instanceId: effectiveInstanceId }"
          >
            <Plus :size="14" aria-hidden="true" />
            {{ t("backups.instanceCreate") }}
          </button>
        </div>
        <div v-if="snapshots.length" class="field">
          <label for="snapshot-restore-name" class="field-label">{{ t("backups.instanceName") }}</label>
          <input id="snapshot-restore-name" v-model="restoredName" class="input" maxlength="128" />
        </div>
        <ul v-if="snapshots.length" class="stack">
          <li v-for="receipt in snapshots" :key="receipt.backupId" class="row-wrap">
            <span class="mono" :title="receipt.sha256">{{ formatShortId(receipt.backupId, 12) }}</span>
            <span class="tabular">{{ formatBytes(receipt.bytes) }} · {{ formatTimestamp(receipt.createdAt, locale) }}</span>
            <StatusBadge v-if="receipt.redisIncluded" status="ok" :label="t('backups.redisIncluded')" />
            <button
              type="button"
              class="btn btn-sm"
              :disabled="!restoredName.trim() || busy"
              @click="snapshotSelection = { instanceId: effectiveInstanceId, receipt }"
            >
              <RotateCcw :size="13" aria-hidden="true" />
              {{ t("backups.instanceRestore") }}
            </button>
          </li>
        </ul>
      </div>
    </CapabilityGate>

    <CapabilityGate capability="backups.sqlite">
      <div class="panel panel-body stack">
        <div class="row-wrap" style="align-items: flex-end">
          <div class="field" style="flex: 1; min-width: 240px">
            <label class="field-label" for="bk-src">{{ t("backups.sourcePath") }}</label>
            <input
              id="bk-src"
              v-model="sourcePath"
              type="text"
              class="input mono"
              list="sqlite-db-suggestions"
              placeholder="data/db/example.sqlite"
            />
            <datalist id="sqlite-db-suggestions">
              <option v-for="db in sqliteDbs" :key="db.path" :value="db.path" />
            </datalist>
          </div>
          <button
            type="button"
            class="btn btn-primary"
            :disabled="!effectiveInstanceId || !sourcePath.trim() || busy"
            @click="showCreateModal = true"
          >
            <Plus :size="14" aria-hidden="true" />
            {{ t("backups.createBackup") }}
          </button>
        </div>
      </div>

      <div class="panel">
        <div class="panel-header">
          <h2 class="panel-title">
            <Archive :size="15" aria-hidden="true" />
            SQLite Snapshots ({{ backups.length }})
          </h2>
          <input
            v-model="restoreTargetPath"
            type="text"
            class="input mono"
            style="max-width: 280px"
            :placeholder="t('backups.targetPath')"
          />
        </div>
        <div class="table-wrap">
          <table class="data-table">
            <thead>
              <tr>
                <th>Backup ID</th>
                <th>Source</th>
                <th>Size</th>
                <th>SHA-256</th>
                <th>Created</th>
                <th>Action</th>
              </tr>
            </thead>
            <tbody>
              <tr v-if="backups.length === 0">
                <td colspan="6" class="text-muted text-sm">{{ t("status.not_observed") }}</td>
              </tr>
              <tr v-for="b in backups" :key="b.backupId">
                <td class="mono text-xs">{{ formatShortId(b.backupId, 12) }}</td>
                <td class="mono text-xs">{{ b.sourcePath }}</td>
                <td class="tabular text-xs">{{ formatBytes(b.bytes) }}</td>
                <td class="mono text-xs">{{ formatShortId(b.sha256, 14) }}</td>
                <td class="tabular text-xs">{{ formatTimestamp(b.createdAt, locale) }}</td>
                <td>
                  <button type="button" class="btn btn-sm" @click="runRestorePreview(b)">
                    <RotateCcw :size="13" aria-hidden="true" />
                    {{ t("backups.restorePreview") }}
                  </button>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>

      <div v-if="restorePreview" class="panel panel-body stack">
        <h3 class="panel-title">{{ t("backups.restorePreview") }}</h3>
        <div class="kv-grid">
          <span class="kv-key">Backup ID</span>
          <span class="kv-val mono">{{ restorePreview.backupId }}</span>
          <span class="kv-key">{{ t("backups.targetPath") }}</span>
          <span class="kv-val mono">{{ restorePreview.targetPath }}</span>
          <span class="kv-key">Conflict</span>
          <span class="kv-val">
            <StatusBadge :status="restorePreview.conflict === 'none' ? 'ok' : 'conflict'" :label="restorePreview.conflict" />
          </span>
          <span class="kv-key">Revision</span>
          <span class="kv-val mono text-xs">{{ formatShortId(restorePreview.revision, 18) }}</span>
        </div>
        <div>
          <button
            type="button"
            class="btn btn-danger"
            :disabled="restorePreview.conflict !== 'none' || busy"
            @click="showRestoreModal = true"
          >
            {{ t("backups.confirmRestore") }}
          </button>
        </div>
      </div>
    </CapabilityGate>

    <!-- Honest capability degradations -->
    <div class="grid-3">
      <CapabilityGate capability="backups.encryption" compact />
      <CapabilityGate capability="backups.migration" compact>
        <div class="panel panel-body stack">
          <h2 class="panel-title">{{ t("backups.migrationTitle") }}</h2>
          <p class="text-sm text-secondary">{{ t("backups.migrationCli") }}</p>
          <code>tsukimi migration --data-dir &lt;destination-data-root&gt; target</code>
        </div>
      </CapabilityGate>
    </div>

    <ConfirmModal
      :open="snapshotSelection !== null"
      :title="t(snapshotSelection?.receipt ? 'backups.instanceRestore' : 'backups.instanceCreate')"
      :scope="snapshotSelection?.receipt ? `${restoredName} · ${snapshotSelection.receipt.sha256}` : effectiveInstanceId"
      :impact="t(snapshotSelection?.receipt ? 'backups.instanceRestoreImpact' : 'backups.instanceCreateImpact')"
      require-sensitive-consent
      :loading="busy"
      @close="snapshotSelection = null"
      @confirm="confirmSnapshot"
    />

    <ConfirmModal
      :open="showCreateModal"
      :title="t('backups.createBackup')"
      :scope="`${effectiveInstanceId.slice(0, 8)} · ${sourcePath}`"
      :impact="t('backups.sensitiveNotice')"
      require-sensitive-consent
      :loading="busy"
      @close="showCreateModal = false"
      @confirm="confirmCreateBackup"
    />

    <ConfirmModal
      :open="showRestoreModal"
      :title="t('backups.confirmRestore')"
      :scope="restorePreview?.targetPath"
      :impact="'Requires stopped instance; writes strictly to unoccupied path without overwriting existing files.'"
      danger
      require-sensitive-consent
      :loading="busy"
      @close="showRestoreModal = false"
      @confirm="confirmRestore"
    />
  </div>
</template>
