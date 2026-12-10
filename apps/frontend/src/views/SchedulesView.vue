<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { useRoute } from "vue-router";
import { useI18n } from "vue-i18n";
import type { InstanceSchedule, ScheduleInput, ScheduleRun } from "@tsukimi/types";
import { CalendarClock, Plus, RefreshCw, Info } from "lucide-vue-next";
import StatusBadge from "@/components/ui/StatusBadge.vue";
import CapabilityGate from "@/components/ui/CapabilityGate.vue";
import ConfirmModal from "@/components/ui/ConfirmModal.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import { useConnectionStore } from "@/stores/connection";
import { useWorkspaceStore } from "@/stores/workspace";
import { useToastStore } from "@/stores/toast";
import { formatShortId, formatTimestamp, newIdempotencyKey } from "@/utils/format";

const route = useRoute();
const { t, locale } = useI18n();
const connection = useConnectionStore();
const workspace = useWorkspaceStore();
const toast = useToastStore();

const routeInstanceId = computed(() => (typeof route.params.id === "string" ? route.params.id : null));
const selectedInstanceId = ref(routeInstanceId.value ?? "");
const effectiveInstanceId = computed(() => routeInstanceId.value ?? selectedInstanceId.value);

const schedules = ref<InstanceSchedule[]>([]);
const selectedSchedule = ref<InstanceSchedule | null>(null);
const runs = ref<ScheduleRun[]>([]);
const loading = ref(false);
const saving = ref(false);
const error = ref<unknown>(null);

// Create / Edit modal state
const editorOpen = ref(false);
const editingId = ref<string | null>(null);
const editingRevision = ref<number | null>(null);
const formAction = ref<"restart" | "sqlite_backup">("restart");
const formSqlitePath = ref("");
const formRecurrenceKind = ref<"interval" | "daily">("interval");
const formIntervalSeconds = ref(3600);
const formDailyHour = ref(4);
const formDailyMinute = ref(0);
const formUtcOffset = ref(480);
const formMissedPolicy = ref<"skip" | "run_once">("skip");
const formEnabled = ref(true);

async function loadSchedules(): Promise<void> {
  if (!effectiveInstanceId.value || !connection.hasCapability("schedules.restart")) return;
  loading.value = true;
  error.value = null;
  try {
    const page = await connection.getClient().instanceSchedules(effectiveInstanceId.value, { limit: 50 });
    schedules.value = page.items;
  } catch (err) {
    error.value = err;
  } finally {
    loading.value = false;
  }
}

async function loadRuns(schedule: InstanceSchedule): Promise<void> {
  selectedSchedule.value = schedule;
  loading.value = true;
  error.value = null;
  try {
    const page = await connection
      .getClient()
      .instanceScheduleRuns(effectiveInstanceId.value, schedule.id, { limit: 50 });
    runs.value = page.items;
  } catch (err) {
    error.value = err;
  } finally {
    loading.value = false;
  }
}

function openCreate(): void {
  editingId.value = null;
  editingRevision.value = null;
  formAction.value = "restart";
  formSqlitePath.value = "";
  formRecurrenceKind.value = "interval";
  formIntervalSeconds.value = 3600;
  formDailyHour.value = 4;
  formDailyMinute.value = 0;
  formUtcOffset.value = 480;
  formMissedPolicy.value = "skip";
  formEnabled.value = true;
  editorOpen.value = true;
}

function openEdit(item: InstanceSchedule): void {
  editingId.value = item.id;
  editingRevision.value = item.revision;
  formAction.value = item.action;
  formSqlitePath.value = item.sqlitePath ?? "";
  if (item.recurrence.kind === "interval") {
    formRecurrenceKind.value = "interval";
    formIntervalSeconds.value = item.recurrence.intervalSeconds;
  } else {
    formRecurrenceKind.value = "daily";
    formDailyHour.value = item.recurrence.hour;
    formDailyMinute.value = item.recurrence.minute;
    formUtcOffset.value = item.recurrence.utcOffsetMinutes;
  }
  formMissedPolicy.value = item.missedPolicy;
  formEnabled.value = item.enabled;
  editorOpen.value = true;
}

async function saveSchedule(payload: { confirmedSensitive: boolean }): Promise<void> {
  if (!effectiveInstanceId.value) return;
  saving.value = true;
  error.value = null;
  try {
    const body: ScheduleInput = {
      confirmed: true,
      ...(editingRevision.value !== null ? { revision: editingRevision.value } : {}),
      action: formAction.value,
      ...(formAction.value === "sqlite_backup"
        ? { sqlitePath: formSqlitePath.value.trim(), confirmedSensitive: payload.confirmedSensitive }
        : {}),
      recurrence:
        formRecurrenceKind.value === "interval"
          ? { kind: "interval", intervalSeconds: formIntervalSeconds.value }
          : {
              kind: "daily",
              hour: formDailyHour.value,
              minute: formDailyMinute.value,
              utcOffsetMinutes: formUtcOffset.value,
            },
      missedPolicy: formMissedPolicy.value,
      enabled: formEnabled.value,
    };
    const client = connection.getClient();
    if (editingId.value) {
      await client.updateInstanceSchedule(effectiveInstanceId.value, editingId.value, body, newIdempotencyKey());
    } else {
      await client.createInstanceSchedule(effectiveInstanceId.value, body, newIdempotencyKey());
    }
    editorOpen.value = false;
    toast.push("ok", t("schedules.title"));
    await loadSchedules();
  } catch (err) {
    error.value = err;
  } finally {
    saving.value = false;
  }
}

watch(effectiveInstanceId, () => {
  selectedSchedule.value = null;
  runs.value = [];
  void loadSchedules();
});

onMounted(() => {
  if (!selectedInstanceId.value && workspace.unifiedInstances[0]) {
    selectedInstanceId.value = workspace.unifiedInstances[0].id;
  }
  void loadSchedules();
});
</script>

<template>
  <div class="page-shell">
    <header class="page-header">
      <div class="page-header-main">
        <h1 class="page-title">{{ t("schedules.title") }}</h1>
        <p class="page-subtitle">{{ t("schedules.subtitle") }}</p>
      </div>
      <div class="page-actions">
        <select
          v-if="!routeInstanceId"
          v-model="selectedInstanceId"
          class="select"
          style="width: 220px"
        >
          <option value="">— {{ t("actions.selectInstance") }} —</option>
          <option v-for="inst in workspace.unifiedInstances" :key="inst.id" :value="inst.id">
            {{ inst.name }}
          </option>
        </select>
        <button type="button" class="btn" :disabled="!effectiveInstanceId || loading" @click="loadSchedules">
          <RefreshCw :size="14" aria-hidden="true" />
          {{ t("actions.refresh") }}
        </button>
        <button
          v-if="connection.hasCapability('schedules.restart') && effectiveInstanceId"
          type="button"
          class="btn btn-primary"
          @click="openCreate"
        >
          <Plus :size="14" aria-hidden="true" />
          {{ t("schedules.createSchedule") }}
        </button>
      </div>
    </header>

    <div class="banner banner-info">
      <Info :size="16" class="banner-icon" aria-hidden="true" />
      <div class="banner-body">
        <span class="banner-text">{{ t("schedules.dstNote") }}</span>
      </div>
    </div>

    <ErrorBanner v-if="error" :error="error" />

    <CapabilityGate capability="schedules.restart">
      <div class="panel">
        <div class="table-wrap">
          <table class="data-table">
            <thead>
              <tr>
                <th>Action</th>
                <th>Recurrence</th>
                <th>Missed Policy</th>
                <th>Status</th>
                <th>{{ t("schedules.nextRunAt") }}</th>
                <th>Actions</th>
              </tr>
            </thead>
            <tbody>
              <tr v-if="schedules.length === 0">
                <td colspan="6" class="text-muted text-sm">{{ t("status.not_observed") }}</td>
              </tr>
              <tr v-for="s in schedules" :key="s.id">
                <td>
                  <span style="font-weight: 600">
                    {{ s.action === "restart" ? t("schedules.actionRestart") : t("schedules.actionSqliteBackup") }}
                  </span>
                  <div v-if="s.sqlitePath" class="text-xs text-muted mono">{{ s.sqlitePath }}</div>
                </td>
                <td class="mono text-xs">
                  <template v-if="s.recurrence.kind === 'interval'">
                    every {{ s.recurrence.intervalSeconds }}s
                  </template>
                  <template v-else>
                    daily {{ String(s.recurrence.hour).padStart(2, "0") }}:{{ String(s.recurrence.minute).padStart(2, "0") }}
                    (UTC{{ s.recurrence.utcOffsetMinutes >= 0 ? "+" : "" }}{{ s.recurrence.utcOffsetMinutes }}m)
                  </template>
                </td>
                <td class="mono text-xs">{{ s.missedPolicy }}</td>
                <td><StatusBadge :status="s.enabled ? 'enabled' : 'disabled'" /></td>
                <td class="tabular text-xs">{{ formatTimestamp(s.nextRunAt, locale) }}</td>
                <td>
                  <div class="row">
                    <button type="button" class="btn btn-sm" @click="openEdit(s)">
                      {{ t("actions.edit") }}
                    </button>
                    <button type="button" class="btn btn-sm btn-ghost" @click="loadRuns(s)">
                      {{ t("schedules.runHistory") }}
                    </button>
                  </div>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>

      <div v-if="selectedSchedule" class="panel">
        <div class="panel-header">
          <h2 class="panel-title">
            <CalendarClock :size="15" aria-hidden="true" />
            {{ t("schedules.runHistory") }} · #{{ formatShortId(selectedSchedule.id) }}
          </h2>
        </div>
        <div class="table-wrap">
          <table class="data-table">
            <thead>
              <tr>
                <th>Scheduled For</th>
                <th>State</th>
                <th>Skip Reason</th>
                <th>Task ID</th>
                <th>Error</th>
              </tr>
            </thead>
            <tbody>
              <tr v-if="runs.length === 0">
                <td colspan="5" class="text-muted text-sm">{{ t("status.not_observed") }}</td>
              </tr>
              <tr v-for="r in runs" :key="r.id">
                <td class="tabular text-xs">{{ formatTimestamp(r.scheduledFor, locale) }}</td>
                <td><StatusBadge :status="r.state" /></td>
                <td class="mono text-xs">{{ r.skipReason ?? "—" }}</td>
                <td class="mono text-xs">{{ formatShortId(r.taskId) }}</td>
                <td class="mono text-xs text-danger">{{ r.errorCode ?? "—" }}</td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>
    </CapabilityGate>

    <div class="grid-2">
      <CapabilityGate capability="schedules.ianaTimeZone" compact />
      <CapabilityGate capability="schedules.checkUpdates" compact />
    </div>

    <ConfirmModal
      :open="editorOpen"
      :title="editingId ? t('actions.edit') : t('schedules.createSchedule')"
      :require-sensitive-consent="formAction === 'sqlite_backup'"
      :loading="saving"
      @close="editorOpen = false"
      @confirm="saveSchedule"
    >
      <div class="stack">
        <div class="field">
          <label class="field-label">Action</label>
          <select v-model="formAction" class="select">
            <option value="restart">{{ t("schedules.actionRestart") }}</option>
            <option
              value="sqlite_backup"
              :disabled="!connection.hasCapability('schedules.sqliteBackup')"
            >
              {{ t("schedules.actionSqliteBackup") }}
            </option>
          </select>
        </div>

        <div v-if="formAction === 'sqlite_backup'" class="field">
          <label class="field-label">{{ t("backups.sourcePath") }}</label>
          <input v-model="formSqlitePath" type="text" class="input mono" placeholder="data/db/example.sqlite" />
        </div>

        <div class="field">
          <label class="field-label">Recurrence</label>
          <select v-model="formRecurrenceKind" class="select">
            <option value="interval">{{ t("schedules.recurrenceInterval") }}</option>
            <option value="daily">{{ t("schedules.recurrenceDaily") }}</option>
          </select>
        </div>

        <div v-if="formRecurrenceKind === 'interval'" class="field">
          <label class="field-label">Seconds (300 – 604800)</label>
          <input v-model.number="formIntervalSeconds" type="number" class="input tabular" min="300" max="604800" />
        </div>

        <div v-else class="grid-3">
          <div class="field">
            <label class="field-label">Hour (0–23)</label>
            <input v-model.number="formDailyHour" type="number" class="input tabular" min="0" max="23" />
          </div>
          <div class="field">
            <label class="field-label">Minute (0–59)</label>
            <input v-model.number="formDailyMinute" type="number" class="input tabular" min="0" max="59" />
          </div>
          <div class="field">
            <label class="field-label">UTC Offset (min)</label>
            <input v-model.number="formUtcOffset" type="number" class="input tabular" min="-840" max="840" />
          </div>
        </div>

        <div class="field">
          <label class="field-label">Missed Window Policy</label>
          <select v-model="formMissedPolicy" class="select">
            <option value="skip">{{ t("schedules.missedSkip") }}</option>
            <option value="run_once">{{ t("schedules.missedRunOnce") }}</option>
          </select>
        </div>

        <label class="checkbox-row">
          <input v-model="formEnabled" type="checkbox" />
          <span>{{ t("actions.enable") }}</span>
        </label>
      </div>
    </ConfirmModal>
  </div>
</template>
