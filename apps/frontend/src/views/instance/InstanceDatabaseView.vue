<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { useRoute } from "vue-router";
import { useI18n } from "vue-i18n";
import type {
  InstanceRedisStatus,
  LevelDbInspection,
  RedisKey,
  RedisValuePage,
  RedisWriteChange,
  RedisWritePreview,
  RedisWriteReceipt,
  SqliteDatabaseScan,
  SqliteDataPage,
  SqliteSchema,
} from "@tsukimi/types";
import {
  Database,
  RefreshCw,
  Search,
  Edit3,
  Trash2,
  Download,
  ShieldAlert,
} from "lucide-vue-next";
import StatusBadge from "@/components/ui/StatusBadge.vue";
import CapabilityGate from "@/components/ui/CapabilityGate.vue";
import ConfirmModal from "@/components/ui/ConfirmModal.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import UiSelect, { type SelectOption } from "@/components/ui/UiSelect.vue";
import UiTooltip from "@/components/ui/UiTooltip.vue";
import { useConnectionStore } from "@/stores/connection";
import { useToastStore } from "@/stores/toast";
import { formatBytes, formatDurationMs, newIdempotencyKey } from "@/utils/format";
import { decodeHexSafe, utf8ToHex } from "@/utils/hex";

const route = useRoute();
const { t } = useI18n();
const connection = useConnectionStore();
const toast = useToastStore();

const instanceId = computed(() => String(route.params.id ?? ""));
const activeTab = ref<"redis" | "sqlite" | "leveldb">("redis");
const error = ref<unknown>(null);

// Redis state
const redisStatus = ref<InstanceRedisStatus | null>(null);
const redisDb = ref(0);
const redisKeys = ref<RedisKey[]>([]);
const redisNextCursor = ref<string | null>(null);
const redisOmitted = ref(0);
const redisSelectedKey = ref<RedisValuePage | null>(null);
const redisLoading = ref(false);
const redisEditDraft = ref("");
const redisPreview = ref<{ change: RedisWriteChange; preview: RedisWritePreview } | null>(null);
const redisWriteReceipt = ref<RedisWriteReceipt | null>(null);
const redisApplying = ref(false);

// SQLite state
const sqliteConsented = ref(false);
const sqliteScan = ref<SqliteDatabaseScan | null>(null);
const selectedSqliteDb = ref("");
const sqliteSchema = ref<SqliteSchema | null>(null);
const selectedTable = ref("");
const sqlitePage = ref<SqliteDataPage | null>(null);
const sqliteOffset = ref(0);
const sqliteLoading = ref(false);

// LevelDB state
const leveldbPath = ref("data/leveldb");
const leveldbResult = ref<LevelDbInspection | null>(null);
const leveldbLoading = ref(false);

const canRedisWrite = computed(() => connection.hasCapability("database.redisWrite"));

const redisDbOptions: SelectOption[] = Array.from({ length: 16 }, (_, idx) => ({
  value: String(idx),
  label: `DB ${idx}`,
}));

const sqliteDbOptions = computed<SelectOption[]>(() =>
  (sqliteScan.value?.items ?? []).map((db) => ({
    value: db.path,
    label: db.path,
    description: `${formatBytes(db.bytes)} · ${db.journalMode}`,
  })),
);

const sqliteTableOptions = computed<SelectOption[]>(() =>
  (sqliteSchema.value?.tables ?? []).map((tbl) => ({
    value: tbl.name,
    label: tbl.name,
    badge: `${tbl.columns.length} cols`,
  })),
);

async function loadRedisStatus(): Promise<void> {
  if (!connection.hasCapability("database.redisRead")) return;
  redisLoading.value = true;
  error.value = null;
  try {
    redisStatus.value = await connection.getClient().instanceRedisStatus(instanceId.value);
  } catch (err) {
    error.value = err;
  } finally {
    redisLoading.value = false;
  }
}

async function scanRedis(cursor: string | null = null): Promise<void> {
  redisLoading.value = true;
  error.value = null;
  try {
    const page = await connection.getClient().scanInstanceRedis(
      instanceId.value,
      { database: redisDb.value, cursor, limit: 16 },
      newIdempotencyKey(),
    );
    redisKeys.value = cursor ? [...redisKeys.value, ...page.keys] : page.keys;
    redisNextCursor.value = page.nextCursor;
    redisOmitted.value = page.omittedEntries;
  } catch (err) {
    error.value = err;
  } finally {
    redisLoading.value = false;
  }
}

async function readRedisKey(keyHex: string): Promise<void> {
  redisLoading.value = true;
  error.value = null;
  redisWriteReceipt.value = null;
  try {
    const page = await connection.getClient().readInstanceRedisKey(
      instanceId.value,
      { database: redisDb.value, keyHex, limit: 32 },
      newIdempotencyKey(),
    );
    redisSelectedKey.value = page;
    if (page.key.keyType === "string" && page.entries[0]) {
      const decoded = decodeHexSafe(page.entries[0].valueHex);
      redisEditDraft.value = decoded.text ?? "";
    }
  } catch (err) {
    error.value = err;
  } finally {
    redisLoading.value = false;
  }
}

async function previewRedisMutation(action: "replaceString" | "deleteString"): Promise<void> {
  if (!redisSelectedKey.value) return;
  redisLoading.value = true;
  error.value = null;
  try {
    const change: RedisWriteChange =
      action === "replaceString"
        ? {
            database: redisDb.value,
            keyHex: redisSelectedKey.value.key.keyHex,
            action: "replaceString",
            valueHex: utf8ToHex(redisEditDraft.value),
          }
        : {
            database: redisDb.value,
            keyHex: redisSelectedKey.value.key.keyHex,
            action: "deleteString",
          };
    const preview = await connection
      .getClient()
      .previewInstanceRedisWrite(instanceId.value, change, newIdempotencyKey());
    redisPreview.value = { change, preview };
  } catch (err) {
    error.value = err;
  } finally {
    redisLoading.value = false;
  }
}

async function confirmRedisWrite(): Promise<void> {
  if (!redisPreview.value) return;
  redisApplying.value = true;
  error.value = null;
  try {
    const receipt = await connection.getClient().applyInstanceRedisWrite(
      instanceId.value,
      {
        change: redisPreview.value.change,
        token: redisPreview.value.preview.token,
        expiresAt: redisPreview.value.preview.expiresAt,
        confirmed: true,
      },
      newIdempotencyKey(),
    );
    const keyHex = redisPreview.value.change.keyHex;
    redisPreview.value = null;
    redisWriteReceipt.value = receipt;
    toast.push(
      receipt.outcome === "applied" ? "ok" : "warn",
      receipt.outcome === "applied"
        ? t("database.redisWriteApplied")
        : t("database.redisWriteResult", { outcome: receipt.outcome }),
    );
    await readRedisKey(keyHex);
  } catch (err) {
    error.value = err;
  } finally {
    redisApplying.value = false;
  }
}

// SQLite methods
async function runSqliteScan(): Promise<void> {
  sqliteLoading.value = true;
  error.value = null;
  try {
    sqliteConsented.value = true;
    sqliteScan.value = await connection
      .getClient()
      .scanInstanceSqlite(instanceId.value, { confirmedSensitive: true }, newIdempotencyKey());
    if (sqliteScan.value.items[0]) {
      selectedSqliteDb.value = sqliteScan.value.items[0].path;
      await loadSqliteSchema();
    }
  } catch (err) {
    error.value = err;
  } finally {
    sqliteLoading.value = false;
  }
}

async function loadSqliteSchema(): Promise<void> {
  if (!selectedSqliteDb.value) return;
  sqliteLoading.value = true;
  error.value = null;
  sqlitePage.value = null;
  try {
    sqliteSchema.value = await connection
      .getClient()
      .instanceSqliteSchema(
        instanceId.value,
        { path: selectedSqliteDb.value, confirmedSensitive: true },
        newIdempotencyKey(),
      );
    if (sqliteSchema.value.tables[0]) {
      selectedTable.value = sqliteSchema.value.tables[0].name;
      await querySqlite(0);
    }
  } catch (err) {
    error.value = err;
  } finally {
    sqliteLoading.value = false;
  }
}

async function querySqlite(offset = 0): Promise<void> {
  if (!selectedSqliteDb.value || !selectedTable.value) return;
  sqliteLoading.value = true;
  error.value = null;
  try {
    sqliteOffset.value = offset;
    sqlitePage.value = await connection.getClient().queryInstanceSqlite(
      instanceId.value,
      {
        path: selectedSqliteDb.value,
        table: selectedTable.value,
        limit: 50,
        offset,
        confirmedSensitive: true,
      },
      newIdempotencyKey(),
    );
  } catch (err) {
    error.value = err;
  } finally {
    sqliteLoading.value = false;
  }
}

function onSelectSqliteDb(nextPath: string): void {
  selectedSqliteDb.value = nextPath;
  void loadSqliteSchema();
}

function onSelectSqliteTable(nextTable: string): void {
  selectedTable.value = nextTable;
  void querySqlite(0);
}

async function exportSqlite(format: "csv" | "json"): Promise<void> {
  if (!selectedSqliteDb.value || !selectedTable.value) return;
  error.value = null;
  try {
    const res = await connection.getClient().exportInstanceSqlite(
      instanceId.value,
      {
        path: selectedSqliteDb.value,
        table: selectedTable.value,
        limit: 50,
        offset: sqliteOffset.value,
        confirmedSensitive: true,
        format,
      },
      newIdempotencyKey(),
    );
    const mime = format === "csv" ? "text/csv;charset=utf-8" : "application/json;charset=utf-8";
    const blob = new Blob([res.content], { type: mime });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `${selectedTable.value}-page.${format}`;
    a.click();
    URL.revokeObjectURL(url);
    toast.push("ok", t("database.sqliteExported", { rows: res.rows, format: format.toUpperCase() }));
  } catch (err) {
    error.value = err;
  }
}

async function runLevelDbInspect(): Promise<void> {
  if (!leveldbPath.value.trim()) return;
  leveldbLoading.value = true;
  error.value = null;
  try {
    leveldbResult.value = await connection
      .getClient()
      .inspectLevelDb(instanceId.value, { path: leveldbPath.value.trim() }, newIdempotencyKey());
  } catch (err) {
    error.value = err;
  } finally {
    leveldbLoading.value = false;
  }
}

function formatHexDisplay(hex: string): string {
  const decoded = decodeHexSafe(hex);
  return decoded.text ?? `0x${hex}`;
}

onMounted(() => {
  void loadRedisStatus();
});
</script>

<template>
  <div class="page-shell">
    <header class="page-header">
      <div class="page-header-main">
        <h2 class="page-title">{{ t("database.title") }}</h2>
        <p class="page-subtitle">{{ t("database.subtitle") }}</p>
      </div>
    </header>

    <ErrorBanner v-if="error" :error="error" />

    <div class="tab-bar" role="tablist">
      <button type="button" role="tab" class="tab-item" :class="{ active: activeTab === 'redis' }" @click="activeTab = 'redis'">
        {{ t("database.tabRedis") }}
      </button>
      <button type="button" role="tab" class="tab-item" :class="{ active: activeTab === 'sqlite' }" @click="activeTab = 'sqlite'">
        {{ t("database.tabSqlite") }}
      </button>
      <button type="button" role="tab" class="tab-item" :class="{ active: activeTab === 'leveldb' }" @click="activeTab = 'leveldb'">
        {{ t("database.tabLeveldb") }}
      </button>
    </div>

    <!-- Redis / Valkey Tab -->
    <section v-if="activeTab === 'redis'" class="stack">
      <CapabilityGate capability="database.redisRead">
        <div class="panel panel-body stack">
          <div class="row-between">
            <div class="row-wrap">
              <Database :size="16" class="text-muted" aria-hidden="true" />
              <span style="font-weight: 600">{{ t("database.managedRedis") }}</span>
              <StatusBadge :status="redisStatus?.state ?? 'unknown'" />
              <span v-if="redisStatus?.ownership" class="badge">{{ redisStatus.ownership }}</span>
              <span v-if="redisStatus?.reason" class="text-xs text-muted mono">{{ redisStatus.reason }}</span>
            </div>
            <button type="button" class="btn btn-sm" :disabled="redisLoading" @click="loadRedisStatus">
              <RefreshCw :size="13" aria-hidden="true" />
              {{ t("actions.refresh") }}
            </button>
          </div>

          <div v-if="redisStatus?.info" class="grid-4">
            <div class="metric-tile">
              <span class="metric-label">{{ t("database.metricVersionPort") }}</span>
              <span class="metric-value mono">{{ redisStatus.info.version }}</span>
              <span class="metric-meta mono">:{{ redisStatus.info.port }} · PID {{ redisStatus.info.pid }}</span>
            </div>
            <div class="metric-tile">
              <span class="metric-label">{{ t("database.metricMemory") }}</span>
              <span class="metric-value tabular">{{ formatBytes(redisStatus.info.memory.usedBytes) }}</span>
              <span class="metric-meta tabular">Peak: {{ formatBytes(redisStatus.info.memory.peakBytes) }}</span>
            </div>
            <div class="metric-tile">
              <span class="metric-label">{{ t("database.metricClientsUptime") }}</span>
              <span class="metric-value tabular">{{ redisStatus.info.clients.connected }}</span>
              <span class="metric-meta tabular">{{ formatDurationMs(redisStatus.info.uptimeSeconds * 1000) }}</span>
            </div>
            <div class="metric-tile">
              <span class="metric-label">{{ t("database.metricPersistence") }}</span>
              <span class="metric-value text-sm">
                RDB: {{ redisStatus.info.persistence.rdbLastSaveOk ? "OK" : "Issue" }}
              </span>
              <span class="metric-meta">
                AOF: {{ redisStatus.info.persistence.aofEnabled ? "On" : "Off" }} · changes: {{ redisStatus.info.persistence.rdbChangesSinceLastSave }}
              </span>
            </div>
          </div>

          <div v-if="redisStatus?.state === 'online'" class="row-wrap">
            <label class="field-label" for="redis-db-sel">{{ t("database.redisDbIndex") }}</label>
            <div style="width: 120px">
              <UiSelect
                id="redis-db-sel"
                :model-value="String(redisDb)"
                :options="redisDbOptions"
                size="sm"
                :searchable="false"
                :aria-label="t('database.redisDbIndex')"
                @update:model-value="(val) => { redisDb = Number(val); }"
              />
            </div>
            <button type="button" class="btn btn-primary btn-sm" :disabled="redisLoading" @click="scanRedis(null)">
              <Search :size="13" aria-hidden="true" />
              {{ t("database.redisScanBtn") }}
            </button>
            <button
              v-if="redisNextCursor"
              type="button"
              class="btn btn-sm"
              :disabled="redisLoading"
              @click="scanRedis(redisNextCursor)"
            >
              {{ t("database.redisLoadNext") }}
            </button>
            <span v-if="redisOmitted > 0" class="text-xs text-muted">
              omitted: {{ redisOmitted }}
            </span>
          </div>
        </div>

        <div v-if="redisWriteReceipt?.outcome === 'unknown'" class="banner banner-danger">
          <ShieldAlert :size="16" class="banner-icon" aria-hidden="true" />
          <div class="banner-body">
            <span class="banner-text">{{ t("database.redisUnknownWarning") }}</span>
          </div>
        </div>

        <div v-if="redisKeys.length > 0" class="grid-2">
          <div class="panel">
            <div class="table-wrap">
              <table class="data-table">
                <thead>
                  <tr>
                    <th>{{ t("database.redisKeyHex") }}</th>
                    <th>{{ t("database.redisType") }}</th>
                    <th>{{ t("database.redisTtl") }}</th>
                  </tr>
                </thead>
                <tbody>
                  <tr
                    v-for="k in redisKeys"
                    :key="k.keyHex"
                    style="cursor: pointer"
                    @click="readRedisKey(k.keyHex)"
                  >
                    <td class="mono text-xs" style="word-break: break-all">{{ formatHexDisplay(k.keyHex) }}</td>
                    <td><span class="badge">{{ k.keyType }}</span></td>
                    <td class="mono text-xs tabular">
                      {{ k.ttlMilliseconds === "-1" ? t("database.redisPersistent") : `${k.ttlMilliseconds} ms` }}
                    </td>
                  </tr>
                </tbody>
              </table>
            </div>
          </div>

          <div v-if="redisSelectedKey" class="panel panel-body stack">
            <div class="row-between">
              <span class="mono" style="font-weight: 600; word-break: break-all">
                {{ formatHexDisplay(redisSelectedKey.key.keyHex) }}
              </span>
              <span class="badge badge-accent">{{ redisSelectedKey.key.keyType }}</span>
            </div>

            <div class="stack-sm">
              <div
                v-for="(entry, idx) in redisSelectedKey.entries"
                :key="idx"
                class="panel-subtle panel-body stack-sm"
                style="padding: 8px 10px"
              >
                <div v-if="entry.fieldHex" class="text-xs text-muted mono">
                  field: {{ formatHexDisplay(entry.fieldHex) }}
                </div>
                <div v-if="entry.score" class="text-xs text-muted mono">score: {{ entry.score }}</div>
                <pre class="code-block text-xs">{{ formatHexDisplay(entry.valueHex) }}</pre>
              </div>
            </div>

            <!-- Scoped String Write / Delete -->
            <div v-if="canRedisWrite && redisSelectedKey.key.keyType === 'string'" class="stack-sm">
              <hr class="divider" />
              <label class="field-label" for="redis-edit-val">{{ t("database.redisEditString") }}</label>
              <textarea id="redis-edit-val" v-model="redisEditDraft" class="textarea textarea-code" />
              <div class="row-wrap">
                <button
                  type="button"
                  class="btn btn-sm btn-primary"
                  :disabled="redisLoading"
                  @click="previewRedisMutation('replaceString')"
                >
                  <Edit3 :size="13" aria-hidden="true" />
                  {{ t("actions.preview") }}
                </button>
                <button
                  type="button"
                  class="btn btn-sm btn-danger"
                  :disabled="redisLoading"
                  @click="previewRedisMutation('deleteString')"
                >
                  <Trash2 :size="13" aria-hidden="true" />
                  {{ t("database.redisDeleteString") }}
                </button>
              </div>
            </div>
          </div>
        </div>
      </CapabilityGate>

      <div class="grid-3">
        <CapabilityGate capability="database.valkey" compact />
        <CapabilityGate capability="database.redisExternal" compact />
        <CapabilityGate capability="database.redisTls" compact />
      </div>
    </section>

    <!-- SQLite Tab -->
    <section v-else-if="activeTab === 'sqlite'" class="stack">
      <CapabilityGate capability="database.sqlite">
        <div class="panel panel-body stack">
          <div class="row-between" style="flex-wrap: wrap">
            <div class="stack-sm" style="gap: 2px">
              <span style="font-weight: 600">{{ t("database.sqliteConsentTitle") }}</span>
              <span class="text-xs text-secondary">{{ t("database.sqliteConsentDesc") }}</span>
            </div>
            <button type="button" class="btn btn-primary btn-sm" :disabled="sqliteLoading" @click="runSqliteScan">
              {{ t("database.sqliteScanBtn") }}
            </button>
          </div>

          <div v-if="sqliteScan && sqliteScan.items.length > 0" class="row-wrap">
            <div style="min-width: 240px; max-width: 340px; flex: 1">
              <UiSelect
                :model-value="selectedSqliteDb"
                :options="sqliteDbOptions"
                size="sm"
                :aria-label="t('database.tabSqlite')"
                @update:model-value="onSelectSqliteDb"
              />
            </div>
            <div v-if="sqliteSchema" style="min-width: 200px; max-width: 280px; flex: 1">
              <UiSelect
                :model-value="selectedTable"
                :options="sqliteTableOptions"
                size="sm"
                :aria-label="t('common.target')"
                @update:model-value="onSelectSqliteTable"
              />
            </div>
            <button v-if="sqlitePage" type="button" class="btn btn-sm" @click="exportSqlite('csv')">
              <Download :size="13" aria-hidden="true" />
              {{ t("database.sqliteExportCsv") }}
            </button>
            <button v-if="sqlitePage" type="button" class="btn btn-sm" @click="exportSqlite('json')">
              <Download :size="13" aria-hidden="true" />
              {{ t("database.sqliteExportJson") }}
            </button>
          </div>

          <div v-if="sqlitePage" class="banner banner-warn">
            <ShieldAlert :size="15" class="banner-icon" aria-hidden="true" />
            <div class="banner-body">
              <span class="text-xs">{{ t("database.sqliteCsvWarning") }}</span>
            </div>
          </div>

          <div v-if="sqlitePage" class="table-wrap">
            <table class="data-table">
              <thead>
                <tr>
                  <th v-for="col in sqlitePage.columns" :key="col">{{ col }}</th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="(row, rIdx) in sqlitePage.rows" :key="rIdx">
                  <td v-for="(cell, cIdx) in row" :key="cIdx" class="mono text-xs">
                    <span v-if="cell.kind === 'null'" class="text-muted">NULL</span>
                    <span v-else>{{ cell.value }}<em v-if="cell.truncated" class="text-muted">…</em></span>
                  </td>
                </tr>
              </tbody>
            </table>
          </div>

          <div v-if="sqlitePage && (sqliteOffset > 0 || sqlitePage.nextOffset !== null)" class="row">
            <button
              type="button"
              class="btn btn-sm"
              :disabled="sqliteOffset === 0 || sqliteLoading"
              @click="querySqlite(Math.max(0, sqliteOffset - 50))"
            >
              {{ t("actions.previous") }}
            </button>
            <button
              type="button"
              class="btn btn-sm"
              :disabled="sqlitePage.nextOffset === null || sqliteLoading"
              @click="querySqlite(sqlitePage.nextOffset ?? 0)"
            >
              {{ t("actions.next") }}
            </button>
          </div>
        </div>
      </CapabilityGate>
      <CapabilityGate capability="database.sqliteWrite" compact />
    </section>

    <!-- LevelDB Tab -->
    <section v-else class="stack">
      <CapabilityGate capability="database.leveldbInspect">
        <div class="panel panel-body stack">
          <p class="text-sm text-secondary" style="margin: 0">{{ t("database.leveldbNotice") }}</p>
          <div class="row-wrap" style="align-items: flex-end">
            <div class="field" style="flex: 1; min-width: 220px">
              <label class="field-label" for="ldb-path">{{ t("database.leveldbPathLabel") }}</label>
              <input id="ldb-path" v-model="leveldbPath" type="text" class="input mono" />
            </div>
            <UiTooltip :text="!leveldbPath.trim() ? t('database.leveldbPathRequired') : undefined">
              <button type="button" class="btn btn-primary" :disabled="leveldbLoading || !leveldbPath.trim()" @click="runLevelDbInspect">
                {{ t("database.leveldbInspectBtn") }}
              </button>
            </UiTooltip>
          </div>

          <div v-if="leveldbResult" class="panel-subtle panel-body kv-grid">
            <span class="kv-key">{{ t("database.leveldbLayout") }}</span>
            <span class="kv-val mono">{{ leveldbResult.layout }}</span>
            <span class="kv-key">{{ t("database.leveldbLockState") }}</span>
            <span class="kv-val"><StatusBadge :status="leveldbResult.lockState" /></span>
            <span class="kv-key">{{ t("database.leveldbLockEvidence") }}</span>
            <span class="kv-val mono">{{ leveldbResult.lockEvidence }}</span>
            <span class="kv-key">{{ t("database.leveldbAccess") }}</span>
            <span class="kv-val mono">{{ leveldbResult.access }}</span>
          </div>
        </div>
      </CapabilityGate>
      <CapabilityGate capability="database.leveldb" compact />
    </section>

    <!-- Redis Write Preview Modal -->
    <ConfirmModal
      :open="redisPreview !== null"
      :title="t('database.redisPreviewTitle')"
      :scope="redisPreview ? `DB ${redisPreview.preview.database} · ${formatHexDisplay(redisPreview.preview.keyHex)}` : undefined"
      :impact="
        redisPreview
          ? `Action: ${redisPreview.preview.action} · Previous: ${redisPreview.preview.previousBytes} B → Planned: ${redisPreview.preview.plannedBytes ?? 0} B · TTL preserved: ${redisPreview.preview.ttlPreserved}`
          : undefined
      "
      danger
      :loading="redisApplying"
      @close="redisPreview = null"
      @confirm="confirmRedisWrite"
    />
  </div>
</template>
