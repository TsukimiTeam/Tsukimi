<script setup lang="ts">
import { computed, getCurrentInstance, inject, ref } from "vue";
import { routerKey } from "vue-router";
import { useI18n } from "vue-i18n";
import { AlertCircle, ChevronDown, ChevronUp, Copy, Check, RefreshCw, Wifi } from "lucide-vue-next";
import { describeError, formatSanitizedDiagnostic, type PresentedError } from "@/utils/errors";

const props = withDefaults(
  defineProps<{
    error: unknown;
    compact?: boolean;
    showNetworkShortcuts?: boolean;
    hideNetworkShortcut?: boolean;
    hideRelogin?: boolean;
  }>(),
  {
    compact: false,
    showNetworkShortcuts: false,
    hideNetworkShortcut: false,
    hideRelogin: false,
  },
);

const emit = defineEmits<{
  retry: [];
  relogin: [];
  resync: [];
  openNetwork: [];
}>();

const { t, te } = useI18n();
const instance = getCurrentInstance();
const router = inject(routerKey, null);
const expanded = ref(false);
const copied = ref(false);

const info = computed<PresentedError>(() => describeError(props.error, t, te));
const showDescription = computed(
  () => Boolean(info.value.description) && info.value.description !== info.value.title,
);
const hasRetryListener = computed(() => Boolean(instance?.vnode.props?.onRetry));
const hasOpenNetworkListener = computed(() => Boolean(instance?.vnode.props?.onOpenNetwork));

const isNetworkRelated = computed(() => {
  if (props.hideNetworkShortcut) return false;
  if (props.showNetworkShortcuts) return true;
  const code = info.value.code.toUpperCase();
  return (
    code.includes("NETWORK") ||
    code.includes("PROXY") ||
    code.includes("DOWNLOAD") ||
    code.includes("TLS") ||
    code.includes("DNS") ||
    code.includes("MIRROR") ||
    code.includes("TIMEOUT") ||
    code === "TRANSPORT_UNAVAILABLE" ||
    code === "REMOTE_CONNECTION_FAILED"
  );
});

function handleOpenNetwork() {
  emit("openNetwork");
  if (!hasOpenNetworkListener.value && router) {
    void router.push("/settings?tab=network");
  }
}

async function copyDiagnostic() {
  const payload = formatSanitizedDiagnostic(info.value);
  try {
    await navigator.clipboard.writeText(payload);
    copied.value = true;
    setTimeout(() => {
      copied.value = false;
    }, 2000);
  } catch {
    expanded.value = true;
  }
}
</script>

<template>
  <div class="banner banner-danger" role="alert">
    <AlertCircle :size="17" class="banner-icon" aria-hidden="true" />
    <div class="banner-body">
      <div class="row-wrap">
        <span class="banner-title">{{ info.title }}</span>
        <code class="text-xs text-muted">{{ info.code }}</code>
        <span v-if="info.requestId" class="text-xs text-muted mono">
          #{{ info.requestId }}
        </span>
      </div>
      <div v-if="showDescription" class="banner-text">{{ info.description }}</div>
      <div v-if="info.dispatched" class="text-xs text-warn">
        {{ t("errors.dispatchedWarning") }}
      </div>

      <div v-if="!compact" class="banner-actions">
        <button
          v-if="info.needsAuth && !hideRelogin"
          type="button"
          class="btn btn-sm btn-primary"
          @click="emit('relogin')"
        >
          {{ t("actions.signInAgain") }}
        </button>
        <button
          v-if="info.needsResync"
          type="button"
          class="btn btn-sm btn-primary"
          @click="emit('resync')"
        >
          <RefreshCw :size="13" aria-hidden="true" />
          {{ t("actions.resyncNow") }}
        </button>
        <button
          v-if="info.retryable && !info.dispatched && hasRetryListener"
          type="button"
          class="btn btn-sm"
          @click="emit('retry')"
        >
          <RefreshCw :size="13" aria-hidden="true" />
          {{ t("actions.retry") }}
        </button>
        <button
          v-if="isNetworkRelated"
          type="button"
          class="btn btn-sm"
          @click="handleOpenNetwork"
        >
          <Wifi :size="13" aria-hidden="true" />
          {{ t("errors.openNetworkSettings") }}
        </button>
        <button
          type="button"
          class="btn btn-sm btn-ghost"
          @click="copyDiagnostic"
        >
          <Check v-if="copied" :size="13" aria-hidden="true" />
          <Copy v-else :size="13" aria-hidden="true" />
          {{ copied ? t("actions.copied") : t("errors.copyDiagnostic") }}
        </button>
        <button
          type="button"
          class="btn btn-sm btn-ghost"
          :aria-expanded="expanded"
          @click="expanded = !expanded"
        >
          <ChevronUp v-if="expanded" :size="13" aria-hidden="true" />
          <ChevronDown v-else :size="13" aria-hidden="true" />
          {{ t("errors.technicalDetails") }}
        </button>
      </div>

      <pre v-if="expanded" class="code-block text-xs">{{ formatSanitizedDiagnostic(info) }}</pre>
    </div>
  </div>
</template>
