<script setup lang="ts">
import { onMounted, ref } from "vue";
import { useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import { Server, Wifi, LogIn, LogOut, ArrowLeft, RefreshCw, Info } from "lucide-vue-next";
import StatusBadge from "@/components/ui/StatusBadge.vue";
import ConfirmModal from "@/components/ui/ConfirmModal.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import EmptyState from "@/components/ui/EmptyState.vue";
import { useConnectionStore } from "@/stores/connection";
import { useToastStore } from "@/stores/toast";
import { formatShortId } from "@/utils/format";

const router = useRouter();
const { t } = useI18n();
const connection = useConnectionStore();
const toast = useToastStore();

const loading = ref(false);
const error = ref<unknown>(null);
const probeResults = ref<Record<string, string>>({});

// Desktop Remote login dialog (never persists passwords)
const loginHostName = ref<string | null>(null);
const username = ref("");
const password = ref("");
const readOnly = ref(false);
const connecting = ref(false);

async function refreshDesktopHosts(): Promise<void> {
  if (!connection.isDesktopShell) return;
  loading.value = true;
  error.value = null;
  try {
    await connection.refreshDesktopRemoteRegistrations();
  } catch (err) {
    error.value = err;
  } finally {
    loading.value = false;
  }
}

async function probeHost(name: string): Promise<void> {
  error.value = null;
  try {
    const res = await connection.probeDesktopRemoteHost(name);
    probeResults.value = { ...probeResults.value, [name]: res.observedHostId };
    toast.push("ok", `${name}: TLS verified (${formatShortId(res.observedHostId, 12)})`);
  } catch (err) {
    error.value = err;
  }
}

function openLogin(name: string): void {
  loginHostName.value = name;
  username.value = "";
  password.value = "";
  readOnly.value = false;
}

async function submitDesktopRemoteLogin(): Promise<void> {
  if (!loginHostName.value || !password.value) return;
  connecting.value = true;
  error.value = null;
  try {
    await connection.connectDesktopRemoteHost(loginHostName.value, {
      ...(username.value.trim() ? { username: username.value.trim() } : {}),
      password: password.value,
      readOnly: readOnly.value,
    });
    password.value = "";
    loginHostName.value = null;
    toast.push("ok", t("hosts.title"));
    await router.push("/");
  } catch (err) {
    error.value = err;
  } finally {
    connecting.value = false;
  }
}

async function disconnectHost(name: string): Promise<void> {
  error.value = null;
  try {
    await connection.disconnectDesktopRemoteHost(name);
    toast.push("info", `${name}: disconnected`);
  } catch (err) {
    error.value = err;
  }
}

onMounted(() => {
  if (connection.isDesktopShell) {
    void refreshDesktopHosts();
  }
});
</script>

<template>
  <div class="page-shell">
    <header class="page-header">
      <div class="page-header-main">
        <h1 class="page-title">{{ t("hosts.title") }}</h1>
        <p class="page-subtitle">{{ t("hosts.subtitle") }}</p>
      </div>
      <div class="page-actions">
        <button
          v-if="connection.kind === 'desktop-remote'"
          type="button"
          class="btn btn-primary"
          @click="connection.returnToLocalDesktop()"
        >
          <ArrowLeft :size="14" aria-hidden="true" />
          {{ t("hosts.returnLocal") }}
        </button>
        <button
          v-if="connection.isDesktopShell"
          type="button"
          class="btn"
          :disabled="loading"
          @click="refreshDesktopHosts"
        >
          <RefreshCw :size="14" aria-hidden="true" />
          {{ t("actions.refresh") }}
        </button>
      </div>
    </header>

    <ErrorBanner v-if="error" :error="error" />

    <!-- Desktop Remote Host Registry -->
    <template v-if="connection.isDesktopShell">
      <div class="panel">
        <div class="panel-header">
          <h2 class="panel-title">{{ t("hosts.desktopRegistrations") }}</h2>
        </div>
        <EmptyState
          v-if="connection.desktopRemoteHosts.length === 0"
          :icon="Server"
          :title="t('hosts.desktopRegistrations')"
          :description="t('hosts.noDesktopHosts')"
        />
        <div v-else class="table-wrap">
          <table class="data-table">
            <thead>
              <tr>
                <th>Name</th>
                <th>Origin</th>
                <th>Host ID</th>
                <th>Status</th>
                <th>Role</th>
                <th>Actions</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="host in connection.desktopRemoteHosts" :key="host.name">
                <td class="mono" style="font-weight: 600">{{ host.name }}</td>
                <td class="mono text-xs">{{ host.origin }}</td>
                <td class="mono text-xs">
                  {{ formatShortId(host.hostId ?? probeResults[host.name], 14) }}
                </td>
                <td><StatusBadge :status="host.status" /></td>
                <td><span class="badge">{{ host.role ?? "—" }}</span></td>
                <td>
                  <div class="row-wrap">
                    <button type="button" class="btn btn-sm" @click="probeHost(host.name)">
                      <Wifi :size="13" aria-hidden="true" />
                      {{ t("hosts.probeTls") }}
                    </button>
                    <button type="button" class="btn btn-sm btn-primary" @click="openLogin(host.name)">
                      <LogIn :size="13" aria-hidden="true" />
                      {{ t("hosts.connectHost") }}
                    </button>
                    <button
                      v-if="host.status === 'connected'"
                      type="button"
                      class="btn btn-sm btn-danger"
                      @click="disconnectHost(host.name)"
                    >
                      <LogOut :size="13" aria-hidden="true" />
                      {{ t("hosts.disconnectHost") }}
                    </button>
                  </div>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>
    </template>

    <!-- Same-Origin HTTPS Web Remote Host -->
    <template v-else-if="connection.kind === 'web-remote-https' || connection.isRemote">
      <div v-if="connection.remoteHostInfo" class="panel panel-body stack">
        <h2 class="panel-title">{{ t("hosts.currentRemoteHost") }}</h2>
        <div class="kv-grid">
          <span class="kv-key">Host ID</span>
          <span class="kv-val mono">{{ connection.remoteHostInfo.hostId }}</span>
          <span class="kv-key">Version / Protocol</span>
          <span class="kv-val mono">{{ connection.remoteHostInfo.version }} · v{{ connection.remoteHostInfo.protocolVersion }}</span>
          <span class="kv-key">{{ t("connection.roleLabel") }}</span>
          <span class="kv-val"><span class="badge badge-accent">{{ connection.remoteHostInfo.role }}</span></span>
          <span class="kv-key">Capabilities</span>
          <span class="kv-val row-wrap">
            <StatusBadge
              v-for="cap in connection.remoteHostInfo.capabilities"
              :key="cap.id"
              :status="cap.status"
              :label="`${cap.id}: ${cap.status}`"
            />
          </span>
        </div>
      </div>
    </template>

    <!-- Loopback HTTP Explanation -->
    <div v-else class="banner banner-info">
      <Info :size="16" class="banner-icon" aria-hidden="true" />
      <div class="banner-body">
        <span class="banner-text">{{ t("hosts.loopbackHint") }}</span>
      </div>
    </div>

    <ConfirmModal
      :open="loginHostName !== null"
      :title="`${t('hosts.connectHost')}: ${loginHostName ?? ''}`"
      :loading="connecting"
      :confirm-label="t('actions.signIn')"
      @close="loginHostName = null; password = ''"
      @confirm="submitDesktopRemoteLogin"
    >
      <div class="stack">
        <div class="field">
          <label class="field-label">{{ t("auth.username") }}</label>
          <input v-model="username" type="text" class="input" :placeholder="t('auth.usernamePlaceholder')" />
        </div>
        <div class="field">
          <label class="field-label">{{ t("auth.password") }}</label>
          <input v-model="password" type="password" class="input" autocomplete="current-password" />
        </div>
        <label class="checkbox-row">
          <input v-model="readOnly" type="checkbox" />
          <span>{{ t("auth.readOnlyMode") }}</span>
        </label>
      </div>
    </ConfirmModal>
  </div>
</template>
