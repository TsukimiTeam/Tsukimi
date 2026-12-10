<script setup lang="ts">
import { computed, onMounted, ref, shallowRef, watch } from "vue";
import { useRoute } from "vue-router";
import { useI18n } from "vue-i18n";
import type { InstanceBridge } from "@tsukimi/types";
import { Eye, EyeOff, RefreshCw, ShieldAlert, Users } from "lucide-vue-next";
import StatusBadge from "@/components/ui/StatusBadge.vue";
import CapabilityGate from "@/components/ui/CapabilityGate.vue";
import EmptyState from "@/components/ui/EmptyState.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import { useConnectionStore } from "@/stores/connection";
import { useWorkspaceStore } from "@/stores/workspace";
import { formatTimestamp, maskIdentifier } from "@/utils/format";

const route = useRoute();
const { t, locale } = useI18n();
const connection = useConnectionStore();
const workspace = useWorkspaceStore();

const instanceId = computed(() => String(route.params.id ?? ""));
const bridge = shallowRef<InstanceBridge | null>(null);
const maskIds = ref(true);
const loading = ref(false);
const error = ref<unknown>(null);

const runtime = computed(() => bridge.value?.runtime ?? null);
const isFresh = computed(() => runtime.value?.fresh === true);
const accounts = computed(() => runtime.value?.snapshot?.accounts ?? []);

function observedSinceFor(adapter: string, accountId: string): number | null {
  const match = runtime.value?.accountsObservedSince.find(
    (a) => a.adapter === adapter && a.accountId === accountId,
  );
  return match?.observedSince ?? null;
}

async function loadAccounts(): Promise<void> {
  if (!connection.hasCapability("bridge.session") && !connection.hasCapability("bridge.configure")) return;
  loading.value = true;
  error.value = null;
  try {
    bridge.value = await connection.getClient().instanceBridge(instanceId.value);
  } catch (err) {
    error.value = err;
  } finally {
    loading.value = false;
  }
}

watch([instanceId, () => workspace.instanceRevisions[instanceId.value]], () => {
  void loadAccounts();
});

onMounted(() => {
  void loadAccounts();
});
</script>

<template>
  <div class="page-shell">
    <header class="page-header">
      <div class="page-header-main">
        <h2 class="page-title">{{ t("accounts.title") }}</h2>
        <p class="page-subtitle">{{ t("accounts.subtitle") }}</p>
      </div>
      <div class="page-actions">
        <button type="button" class="btn btn-sm" @click="maskIds = !maskIds">
          <Eye v-if="maskIds" :size="14" aria-hidden="true" />
          <EyeOff v-else :size="14" aria-hidden="true" />
          {{ maskIds ? t("accounts.revealIds") : t("accounts.maskIds") }}
        </button>
        <button type="button" class="btn btn-sm" :disabled="loading" @click="loadAccounts">
          <RefreshCw :size="14" aria-hidden="true" />
          {{ t("actions.refresh") }}
        </button>
      </div>
    </header>

    <ErrorBanner v-if="error" :error="error" />

    <!-- Honest unsupported notice for accounts.login (no fake QR/login/reconnect buttons) -->
    <CapabilityGate
      capability="accounts.login"
      :title="t('accounts.loginUnsupportedTitle')"
    />

    <CapabilityGate capability="bridge.session">
      <div v-if="runtime && !isFresh" class="banner banner-warn" role="status">
        <ShieldAlert :size="16" class="banner-icon" aria-hidden="true" />
        <div class="banner-body">
          <span class="banner-text">{{ t("accounts.staleWarning") }}</span>
        </div>
      </div>

      <div class="panel">
        <EmptyState
          v-if="!runtime || accounts.length === 0"
          :icon="Users"
          :title="t('accounts.noAccountsTitle')"
          :description="t('accounts.noAccountsDesc')"
        />
        <div v-else class="table-wrap">
          <table class="data-table">
            <thead>
              <tr>
                <th>{{ t("accounts.adapter") }}</th>
                <th>{{ t("accounts.accountId") }}</th>
                <th>{{ t("accounts.nickname") }}</th>
                <th>Status</th>
                <th>{{ t("accounts.observedSince") }}</th>
                <th>{{ t("accounts.onlineSince") }}</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="acc in accounts" :key="`${acc.adapter}:${acc.accountId}`">
                <td class="mono">{{ acc.adapter }}</td>
                <td class="mono">{{ maskIds ? maskIdentifier(acc.accountId) : acc.accountId }}</td>
                <td>{{ acc.nickname ?? "—" }}</td>
                <td>
                  <StatusBadge :status="isFresh ? acc.state : 'unknown'" />
                </td>
                <td class="tabular text-xs">
                  {{ formatTimestamp(observedSinceFor(acc.adapter, acc.accountId), locale) }}
                </td>
                <td class="tabular text-xs">
                  {{ formatTimestamp(acc.onlineSince, locale) }}
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>
    </CapabilityGate>
  </div>
</template>
