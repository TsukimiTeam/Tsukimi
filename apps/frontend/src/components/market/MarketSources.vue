<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { MarketSource, MarketSourceInput } from "@tsukimi/types";
import { RefreshCw, Plus, Trash2, Edit3, Eraser, ShieldCheck } from "lucide-vue-next";
import { useConnectionStore } from "@/stores/connection";
import { useToastStore } from "@/stores/toast";
import { newIdempotencyKey } from "@/utils/format";
import ConfirmModal from "@/components/ui/ConfirmModal.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import UiSelect, { type SelectOption } from "@/components/ui/UiSelect.vue";
import SourcePlatformIcon from "@/components/ui/SourcePlatformIcon.vue";

defineProps<{ sources: MarketSource[]; configured: boolean; busy: boolean }>();
const emit = defineEmits<{ changed: []; sync: [id: string] }>();
const { t: translate } = useI18n();
const connection = useConnectionStore();
const toast = useToastStore();

const draft = ref<MarketSourceInput | null>(null);
const pendingRemove = ref<string | null>(null);
const saving = ref(false);
const error = ref<unknown>(null);

const kindOptions: SelectOption[] = [
  { value: "guoba", label: "GUOBA Markdown" },
  { value: "json", label: "JSON Registry" },
];

const channelOptions: SelectOption[] = [
  { value: "auto", label: "Auto (自动选择)" },
  { value: "github", label: "GitHub", platform: "github" },
  { value: "gitee", label: "Gitee", platform: "gitee" },
];

const sourceTitle = computed(() => (source: MarketSource) => {
  if (source.id === "community") return translate("market.community");
  if (source.id === "maintainer") return translate("market.officialRegistry");
  if (source.id === "personal") return translate("market.personal");
  if (source.id === "installed") return translate("market.installed");
  return translate("market.custom");
});

function edit(source?: MarketSource): void {
  draft.value = source
    ? {
        id: source.id,
        kind: source.kind === "json" ? "json" : "guoba",
        location: source.location,
        branch: source.branch,
        channel: source.channel,
        enabled: source.enabled,
        ttlSeconds: source.ttlSeconds,
        confirmed: true,
      }
    : {
        kind: "guoba",
        location: "",
        branch: "main",
        channel: "auto",
        enabled: true,
        ttlSeconds: 21600,
        confirmed: true,
      };
}

async function saveDraft(): Promise<void> {
  if (!draft.value) return;
  saving.value = true;
  error.value = null;
  try {
    await connection.getClient().setMarketSource(draft.value, newIdempotencyKey());
    draft.value = null;
    toast.push("ok", translate("market.sources"), translate("market.saved"));
    emit("changed");
  } catch (failure) {
    error.value = failure;
  } finally {
    saving.value = false;
  }
}

async function clearCache(sourceId: string): Promise<void> {
  saving.value = true;
  error.value = null;
  try {
    await connection.getClient().clearMarketCache({ sourceId, confirmed: true }, newIdempotencyKey());
    toast.push("ok", translate("market.clearCache"));
    emit("changed");
  } catch (failure) {
    error.value = failure;
  } finally {
    saving.value = false;
  }
}

async function confirmRemove(): Promise<void> {
  if (!pendingRemove.value) return;
  saving.value = true;
  error.value = null;
  try {
    await connection
      .getClient()
      .removeMarketSource({ sourceId: pendingRemove.value, confirmed: true }, newIdempotencyKey());
    pendingRemove.value = null;
    toast.push("ok", translate("actions.delete"));
    emit("changed");
  } catch (failure) {
    error.value = failure;
  } finally {
    saving.value = false;
  }
}

function date(value: number | null): string {
  return value === null ? "—" : new Date(value).toLocaleString();
}
</script>

<template>
  <section class="panel panel-body stack" aria-labelledby="market-sources-title">
    <div class="row-between">
      <h2 id="market-sources-title" class="panel-title">{{ translate("market.sources") }}</h2>
      <button
        v-if="connection.hasCapability('plugins.sourceManagement')"
        class="btn btn-sm btn-soft"
        type="button"
        @click="edit()"
      >
        <Plus :size="13" aria-hidden="true" />
        {{ translate("market.addSource") }}
      </button>
    </div>

    <div class="banner" :class="configured ? 'banner-ok' : 'banner-info'">
      <ShieldCheck :size="16" class="banner-icon" aria-hidden="true" />
      <div class="banner-body">
        <span class="banner-text">
          {{ translate(configured ? "market.registryConfigured" : "market.registryPending") }}
        </span>
      </div>
    </div>

    <ErrorBanner v-if="error" :error="error" />

    <div class="grid-2">
      <article v-for="source in sources" :key="source.id" class="panel-subtle panel-body stack-sm">
        <header class="row-between">
          <div class="row">
            <SourcePlatformIcon
              :url="source.location"
              :source-id="source.id"
              :platform="source.channel !== 'auto' ? source.channel : undefined"
              :size="15"
            />
            <h3 class="panel-title">{{ sourceTitle(source) }}</h3>
          </div>
          <span class="badge" :class="source.enabled ? 'badge-ok' : 'badge-dashed'">
            {{ source.enabled ? translate("market.enabled") : translate("status.disabled") }}
          </span>
        </header>

        <p class="text-xs mono text-muted market-source-url" style="margin: 0">
          {{ source.location || source.id }}
        </p>

        <div class="kv-grid text-xs">
          <span class="kv-key">{{ translate("market.channel") }}</span>
          <span>{{ source.channel }}</span>
          <span class="kv-key">{{ translate("market.sourceCount") }}</span>
          <span class="tabular">{{ source.count }}</span>
          <span class="kv-key">{{ translate("market.lastSuccess") }}</span>
          <span>{{ date(source.lastSuccess) }}</span>
        </div>

        <p v-if="source.error" class="text-warn text-xs mono" style="margin: 0">{{ source.error }}</p>

        <details v-if="source.documents.length" class="dev-accordion">
          <summary>{{ translate("market.documents") }}</summary>
          <div class="dev-accordion-body">
            <pre class="code-block text-xs">{{ JSON.stringify(source.documents, null, 2) }}</pre>
          </div>
        </details>

        <div v-if="source.kind !== 'personal'" class="row-wrap" style="margin-top: auto">
          <button
            v-if="connection.hasCapability('plugins.sync') && source.enabled && (source.id === 'community' || connection.isLocalIpc)"
            class="btn btn-sm btn-soft"
            type="button"
            :disabled="busy || saving"
            @click="emit('sync', source.id)"
          >
            <RefreshCw :size="12" aria-hidden="true" />
            {{ translate("market.syncSource") }}
          </button>
          <template v-if="connection.hasCapability('plugins.sourceManagement')">
            <button
              v-if="source.kind !== 'maintainer'"
              class="btn btn-sm"
              type="button"
              :disabled="saving"
              @click="edit(source)"
            >
              <Edit3 :size="12" aria-hidden="true" />
              {{ translate("actions.edit") }}
            </button>
            <button
              class="btn btn-sm btn-ghost"
              type="button"
              :disabled="saving"
              @click="clearCache(source.id)"
            >
              <Eraser :size="12" aria-hidden="true" />
              {{ translate("market.clearCache") }}
            </button>
            <button
              v-if="source.id !== 'community' && source.id !== 'maintainer'"
              class="btn btn-sm btn-danger"
              type="button"
              :disabled="saving"
              @click="pendingRemove = source.id"
            >
              <Trash2 :size="12" aria-hidden="true" />
              {{ translate("actions.delete") }}
            </button>
          </template>
        </div>
      </article>
    </div>

    <form v-if="draft" class="panel-subtle panel-body stack" @submit.prevent="saveDraft">
      <div class="grid-2">
        <div class="field">
          <label class="field-label" for="index-kind">{{ translate("market.sourceKind") }}</label>
          <UiSelect
            id="index-kind"
            v-model="draft.kind"
            :options="kindOptions"
            :disabled="draft.id === 'community'"
          />
        </div>
        <div v-if="draft.id === 'community'" class="field">
          <label class="field-label" for="index-channel">{{ translate("market.channel") }}</label>
          <UiSelect id="index-channel" v-model="draft.channel" :options="channelOptions" />
        </div>
      </div>

      <div class="field">
        <label class="field-label" for="index-url">{{ translate("market.indexLocation") }}</label>
        <input
          id="index-url"
          v-model="draft.location"
          class="input mono"
          required
          type="url"
          :readonly="draft.id === 'community'"
        />
      </div>

      <div class="grid-2">
        <div class="field">
          <label class="field-label" for="index-branch">{{ translate("market.branch") }}</label>
          <input
            id="index-branch"
            v-model="draft.branch"
            class="input"
            required
            :readonly="draft.id === 'community'"
          />
        </div>
        <div class="field">
          <label class="field-label" for="index-ttl">{{ translate("market.ttl") }}</label>
          <input
            id="index-ttl"
            v-model.number="draft.ttlSeconds"
            type="number"
            min="900"
            max="604800"
            class="input"
            required
          />
        </div>
      </div>

      <label class="checkbox-row">
        <input v-model="draft.enabled" type="checkbox" />
        <span>{{ translate("market.enabled") }}</span>
      </label>

      <div class="row-wrap">
        <button class="btn btn-primary btn-sm" type="submit" :disabled="saving">
          {{ saving ? translate("actions.saving") : translate("actions.save") }}
        </button>
        <button class="btn btn-sm" type="button" @click="draft = null">{{ translate("actions.cancel") }}</button>
      </div>
    </form>

    <ConfirmModal
      :open="pendingRemove !== null"
      :title="translate('market.confirmSourceChange')"
      :scope="pendingRemove ?? undefined"
      :impact="translate('market.protectedState')"
      danger
      :loading="saving"
      @close="pendingRemove = null"
      @confirm="confirmRemove"
    />
  </section>
</template>

<style scoped>
.market-source-url {
  overflow-wrap: anywhere;
}
</style>
