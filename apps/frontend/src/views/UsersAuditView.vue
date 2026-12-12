<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import type {
  RemoteAccount,
  RemoteAuditPage,
  RemoteGrant,
  RemoteRole,
} from "@tsukimi/types";
import { ShieldCheck, Plus, RefreshCw, Edit3 } from "lucide-vue-next";
import StatusBadge from "@/components/ui/StatusBadge.vue";
import CapabilityGate from "@/components/ui/CapabilityGate.vue";
import ConfirmModal from "@/components/ui/ConfirmModal.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import UiSelect, { type SelectOption } from "@/components/ui/UiSelect.vue";
import UiTooltip from "@/components/ui/UiTooltip.vue";
import { useConnectionStore } from "@/stores/connection";
import { useWorkspaceStore } from "@/stores/workspace";
import { useToastStore } from "@/stores/toast";
import { formatShortId, formatTimestamp, newIdempotencyKey } from "@/utils/format";
import { validatePassword, validateRemoteUsername } from "@/utils/validation";

const { t, locale } = useI18n();
const connection = useConnectionStore();
const workspace = useWorkspaceStore();
const toast = useToastStore();

const accounts = ref<RemoteAccount[]>([]);
const auditItems = ref<RemoteAuditPage["items"]>([]);
const auditCursor = ref(0);
const auditHasMore = ref(false);
const loading = ref(false);
const saving = ref(false);
const error = ref<unknown>(null);

const modalOpen = ref(false);
const isEditing = ref(false);
const formUsername = ref("");
const formRole = ref<RemoteRole>("viewer");
const formEnabled = ref(true);
const formPassword = ref("");
const formRevision = ref<number | null>(null);
const grantMatrix = ref<Record<string, { instances: boolean; events: boolean; files: boolean }>>({});

const roleOptions = computed<SelectOption[]>(() => [
  { value: "viewer", label: t("users.roleViewer") },
  { value: "operator", label: t("users.roleOperator") },
  { value: "admin", label: t("users.roleAdmin") },
]);

const usernameError = computed(() =>
  !isEditing.value && formUsername.value ? validateRemoteUsername(formUsername.value.trim()) : null,
);
const passwordError = computed(() => {
  if (isEditing.value && !formPassword.value) return null;
  if (!isEditing.value && !formPassword.value) return "required";
  return validatePassword(formPassword.value);
});

async function loadData(): Promise<void> {
  if (!connection.hasCapability("remote.accounts")) return;
  loading.value = true;
  error.value = null;
  const client = connection.getClient();
  try {
    const [accRes, audRes] = await Promise.all([
      client.remoteAccounts(),
      client.remoteAudit({ after: 0, limit: 50 }),
    ]);
    accounts.value = accRes.items;
    auditItems.value = audRes.items;
    auditCursor.value = audRes.cursor;
    auditHasMore.value = audRes.hasMore;
  } catch (err) {
    error.value = err;
  } finally {
    loading.value = false;
  }
}

async function loadMoreAudit(): Promise<void> {
  if (!auditHasMore.value) return;
  const page = await connection.getClient().remoteAudit({ after: auditCursor.value, limit: 50 });
  auditItems.value = [...auditItems.value, ...page.items];
  auditCursor.value = page.cursor;
  auditHasMore.value = page.hasMore;
}

function initGrantMatrix(existing: RemoteGrant[]): void {
  const next: Record<string, { instances: boolean; events: boolean; files: boolean }> = {};
  for (const inst of workspace.instances) {
    const match = existing.find((g) => g.instanceId === inst.id);
    next[inst.id] = {
      instances: Boolean(match?.modules.includes("instances.read")),
      events: Boolean(match?.modules.includes("events.read")),
      files: Boolean(match?.modules.includes("files.list")),
    };
  }
  grantMatrix.value = next;
}

function openCreate(): void {
  isEditing.value = false;
  formUsername.value = "";
  formRole.value = "viewer";
  formEnabled.value = true;
  formPassword.value = "";
  formRevision.value = null;
  initGrantMatrix([]);
  modalOpen.value = true;
}

function openEdit(account: RemoteAccount): void {
  isEditing.value = true;
  formUsername.value = account.username;
  formRole.value = account.role;
  formEnabled.value = account.enabled;
  formPassword.value = "";
  formRevision.value = account.revision;
  initGrantMatrix(account.grants);
  modalOpen.value = true;
}

function buildGrants(): RemoteGrant[] {
  if (formRole.value === "admin") return [];
  const list: RemoteGrant[] = [];
  for (const [instanceId, flags] of Object.entries(grantMatrix.value)) {
    const modules: RemoteGrant["modules"] = [];
    if (flags.instances) modules.push("instances.read");
    if (flags.events) modules.push("events.read");
    if (flags.files && formRole.value === "operator") modules.push("files.list");
    if (modules.length > 0) {
      list.push({ instanceId, modules });
    }
  }
  return list;
}

async function confirmSave(): Promise<void> {
  if (usernameError.value || passwordError.value) return;
  saving.value = true;
  error.value = null;
  try {
    const client = connection.getClient();
    const grants = buildGrants();
    if (isEditing.value && formRevision.value !== null) {
      await client.updateRemoteAccount(
        formUsername.value,
        {
          role: formRole.value,
          enabled: formEnabled.value,
          grants,
          revision: formRevision.value,
          ...(formPassword.value ? { password: formPassword.value } : {}),
          confirmed: true,
        },
        newIdempotencyKey(),
      );
    } else {
      await client.createRemoteAccount(
        formUsername.value.trim(),
        {
          role: formRole.value,
          enabled: formEnabled.value,
          grants,
          password: formPassword.value,
          confirmed: true,
        },
        newIdempotencyKey(),
      );
    }
    formPassword.value = "";
    modalOpen.value = false;
    toast.push("ok", t("users.title"), t("settings.saved"));
    await loadData();
  } catch (err) {
    error.value = err;
  } finally {
    saving.value = false;
  }
}

onMounted(() => {
  void loadData();
});
</script>

<template>
  <div class="page-shell">
    <header class="page-header">
      <div class="page-header-main">
        <h1 class="page-title">{{ t("users.title") }}</h1>
        <p class="page-subtitle">{{ t("users.subtitle") }}</p>
      </div>
      <div class="page-actions">
        <button type="button" class="btn" :disabled="loading" @click="loadData">
          <RefreshCw :size="14" :class="{ spin: loading }" aria-hidden="true" />
          {{ t("actions.refresh") }}
        </button>
        <button
          v-if="connection.hasCapability('remote.accounts')"
          type="button"
          class="btn btn-primary"
          @click="openCreate"
        >
          <Plus :size="14" aria-hidden="true" />
          {{ t("users.createAccount") }}
        </button>
      </div>
    </header>

    <ErrorBanner v-if="error" :error="error" />

    <CapabilityGate capability="remote.accounts">
      <section class="panel">
        <div class="panel-header">
          <h2 class="panel-title">
            <ShieldCheck :size="15" aria-hidden="true" />
            {{ t("users.title") }} ({{ accounts.length }})
          </h2>
        </div>
        <div class="table-wrap">
          <table class="data-table">
            <thead>
              <tr>
                <th>{{ t("users.username") }}</th>
                <th>{{ t("users.role") }}</th>
                <th>{{ t("common.status") }}</th>
                <th>{{ t("users.grants") }}</th>
                <th>Rev</th>
                <th>{{ t("common.actions") }}</th>
              </tr>
            </thead>
            <tbody>
              <tr v-if="accounts.length === 0">
                <td colspan="6" class="text-muted text-sm">{{ t("status.not_observed") }}</td>
              </tr>
              <tr v-for="acc in accounts" :key="acc.username">
                <td class="mono" style="font-weight: 600">{{ acc.username }}</td>
                <td><span class="badge badge-accent">{{ acc.role }}</span></td>
                <td><StatusBadge :status="acc.enabled ? 'enabled' : 'disabled'" /></td>
                <td class="text-xs mono">
                  {{
                    acc.role === "admin"
                      ? t("users.roleAdmin")
                      : `${acc.grants.length}`
                  }}
                </td>
                <td class="tabular text-xs">{{ acc.revision }}</td>
                <td>
                  <button type="button" class="btn btn-sm" @click="openEdit(acc)">
                    <Edit3 :size="13" aria-hidden="true" />
                    {{ t("actions.edit") }}
                  </button>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </section>

      <section class="panel">
        <div class="panel-header">
          <h2 class="panel-title">{{ t("users.auditLog") }}</h2>
        </div>
        <div class="table-wrap">
          <table class="data-table">
            <thead>
              <tr>
                <th>#</th>
                <th>{{ t("common.time") }}</th>
                <th>{{ t("users.username") }}</th>
                <th>{{ t("common.action") }}</th>
                <th>{{ t("common.result") }}</th>
                <th>{{ t("tasks.belongToInstance") }}</th>
                <th>ID</th>
              </tr>
            </thead>
            <tbody>
              <tr v-if="auditItems.length === 0">
                <td colspan="7" class="text-muted text-sm">{{ t("status.not_observed") }}</td>
              </tr>
              <tr v-for="item in auditItems" :key="item.seq">
                <td class="mono tabular text-xs">#{{ item.seq }}</td>
                <td class="tabular text-xs">{{ formatTimestamp(item.timestamp, locale) }}</td>
                <td class="mono text-xs">{{ formatShortId(item.subject, 12) }}</td>
                <td class="mono text-xs">{{ item.action }}</td>
                <td><StatusBadge :status="item.outcome" /></td>
                <td class="mono text-xs">{{ formatShortId(item.instanceId) }}</td>
                <td class="mono text-xs text-muted">{{ item.requestId }}</td>
              </tr>
            </tbody>
          </table>
        </div>
        <div v-if="auditHasMore" class="panel-footer">
          <button type="button" class="btn btn-sm" @click="loadMoreAudit">
            {{ t("actions.loadMore") }}
          </button>
        </div>
      </section>
    </CapabilityGate>

    <ConfirmModal
      :open="modalOpen"
      :title="isEditing ? t('users.editAccount') : t('users.createAccount')"
      :loading="saving"
      size="lg"
      @close="modalOpen = false; formPassword = ''"
      @confirm="confirmSave"
    >
      <div class="stack">
        <div class="grid-2">
          <div class="field">
            <label class="field-label">{{ t("users.username") }}</label>
            <UiTooltip :text="isEditing ? t('users.editAccount') : undefined" block>
              <input
                v-model="formUsername"
                type="text"
                class="input mono"
                :disabled="isEditing"
                placeholder="ops-viewer"
              />
            </UiTooltip>
            <span v-if="usernameError" class="field-error">{{ usernameError }}</span>
          </div>
          <div class="field">
            <label class="field-label">{{ t("users.role") }}</label>
            <UiSelect
              :model-value="formRole"
              :options="roleOptions"
              @update:model-value="(val) => { formRole = val as RemoteRole; }"
            />
          </div>
        </div>

        <div class="field">
          <label class="field-label">
            {{ isEditing ? t("users.passwordOptional") : t("auth.password") }}
          </label>
          <input
            v-model="formPassword"
            type="password"
            class="input"
            autocomplete="new-password"
          />
          <span v-if="passwordError" class="field-error">{{ t("auth.passwordSetupHint") }}</span>
        </div>

        <label class="checkbox-row">
          <input v-model="formEnabled" type="checkbox" />
          <span>{{ t("actions.enable") }}</span>
        </label>

        <div v-if="formRole !== 'admin'" class="stack-sm">
          <span class="field-label">{{ t("users.grants") }}</span>
          <div v-for="inst in workspace.instances" :key="inst.id" class="panel-subtle panel-body row-between" style="padding: 8px 12px">
            <span class="text-sm" style="font-weight: 600">{{ inst.name }}</span>
            <div v-if="grantMatrix[inst.id]" class="row-wrap">
              <label class="checkbox-row text-xs">
                <input v-model="grantMatrix[inst.id]!.instances" type="checkbox" />
                <span>instances.read</span>
              </label>
              <label class="checkbox-row text-xs">
                <input v-model="grantMatrix[inst.id]!.events" type="checkbox" />
                <span>events.read</span>
              </label>
              <label v-if="formRole === 'operator'" class="checkbox-row text-xs">
                <input v-model="grantMatrix[inst.id]!.files" type="checkbox" />
                <span>files.list</span>
              </label>
            </div>
          </div>
        </div>
      </div>
    </ConfirmModal>
  </div>
</template>
