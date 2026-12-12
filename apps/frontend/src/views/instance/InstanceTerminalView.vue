<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useRoute } from "vue-router";
import { useI18n } from "vue-i18n";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import { SearchAddon } from "@xterm/addon-search";
import type { InstanceProcess, TerminalInputReceipt } from "@tsukimi/types";
import {
  Lock,
  Unlock,
  Search,
  Download,
  Trash2,
  Pause,
  Play,
  Send,
  AlertTriangle,
  Copy,
  ArrowDown,
} from "lucide-vue-next";
import StatusBadge from "@/components/ui/StatusBadge.vue";
import CapabilityGate from "@/components/ui/CapabilityGate.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import UiTooltip from "@/components/ui/UiTooltip.vue";
import { useConnectionStore } from "@/stores/connection";
import { useToastStore } from "@/stores/toast";
import { formatShortId, newIdempotencyKey } from "@/utils/format";
import { chunkUtf8Text } from "@/utils/validation";
import { terminalDocument } from "@/utils/terminal-document";

const MAX_PENDING_CHUNKS = 32;
const MAX_BUFFERED_TEXT = 256 * 1024;
const BOTTOM_THRESHOLD_PX = 24;

const route = useRoute();
const { t } = useI18n();
const connection = useConnectionStore();
const toast = useToastStore();

const instanceId = computed(() => String(route.params.id ?? ""));
const canReadLogs = computed(() => connection.hasCapability("instance.logs"));
const canSendInput = computed(() => connection.hasCapability("terminal.input"));
const canResize = computed(() => connection.hasCapability("terminal.resize"));

const containerRef = ref<HTMLElement | null>(null);
const processInfo = ref<InstanceProcess | null>(null);
const activeSessionId = ref<string | null>(null);
const inputUnlocked = ref(false);
const autoScroll = ref(true);
const userScrolledUp = ref(false);
const unreadLines = ref(0);
const searchQuery = ref("");
const lineInput = ref("");

const gapNotice = ref<number | null>(null);
const sessionChanged = ref(false);
const lastReceipt = ref<TerminalInputReceipt | null>(null);
const pendingQueueLength = ref(0);
const error = ref<unknown>(null);

const hasTailLost = computed(() => {
  const localizedTitle = t("eventNotices.instance_logTailLost");
  return toast.notifications.some(
    (n) =>
      n.instanceId === instanceId.value &&
      (n.title === "instance.logTailLost" || n.title === localizedTitle),
  );
});

const isRunningOwnedSession = computed(
  () => processInfo.value?.state === "running" && Boolean(activeSessionId.value),
);

const interactiveReady = computed(
  () => inputUnlocked.value && canSendInput.value && isRunningOwnedSession.value,
);

const effectiveAutoScroll = computed(() => autoScroll.value && !userScrolledUp.value);

let term: Terminal | null = null;
let fitAddon: FitAddon | null = null;
let searchAddon: SearchAddon | null = null;
let resizeObserver: ResizeObserver | null = null;
let resizeDebounce: ReturnType<typeof setTimeout> | null = null;
let pollLoopAbort: AbortController | null = null;
let viewportEl: HTMLElement | null = null;
let programmaticScroll = false;

let logCursor = 0;
let bufferedPlainText = "";
let inputQueue: string[] = [];
let flushingQueue = false;

function isAtBottom(): boolean {
  if (viewportEl && viewportEl.scrollHeight > viewportEl.clientHeight) {
    const gap = viewportEl.scrollHeight - viewportEl.scrollTop - viewportEl.clientHeight;
    return gap <= BOTTOM_THRESHOLD_PX;
  }
  if (term) {
    const buf = term.buffer.active;
    return buf.viewportY >= buf.baseY - 1;
  }
  return true;
}

function handleUserScroll(): void {
  if (programmaticScroll) return;
  if (isAtBottom()) {
    if (userScrolledUp.value) {
      userScrolledUp.value = false;
      unreadLines.value = 0;
    }
  } else if (autoScroll.value) {
    userScrolledUp.value = true;
  }
}

function scrollToBottomAndResume(): void {
  userScrolledUp.value = false;
  autoScroll.value = true;
  unreadLines.value = 0;
  if (!term) return;
  programmaticScroll = true;
  term.scrollToBottom();
  requestAnimationFrame(() => {
    programmaticScroll = false;
  });
}

function toggleAutoScroll(): void {
  if (effectiveAutoScroll.value) {
    autoScroll.value = false;
  } else {
    scrollToBottomAndResume();
  }
}

function clearInputQueue(): void {
  inputQueue = [];
  pendingQueueLength.value = 0;
}

async function flushInputQueue(): Promise<void> {
  if (flushingQueue) return;
  flushingQueue = true;
  try {
    while (inputQueue.length > 0) {
      const sid = activeSessionId.value;
      if (!sid || !interactiveReady.value) {
        clearInputQueue();
        break;
      }
      const nextChunk = inputQueue.shift();
      pendingQueueLength.value = inputQueue.length;
      if (!nextChunk) continue;
      try {
        const receipt = await connection.getClient().sendTerminalInput(
          instanceId.value,
          { sessionId: sid, input: nextChunk, confirmed: true },
          newIdempotencyKey(),
        );
        lastReceipt.value = receipt;
        if (receipt.deliveryState !== "queued") {
          clearInputQueue();
          break;
        }
      } catch (err) {
        error.value = err;
        clearInputQueue();
        break;
      }
    }
  } finally {
    flushingQueue = false;
  }
}

function enqueueTerminalInput(raw: string): void {
  if (!interactiveReady.value || !raw) return;
  const chunks = chunkUtf8Text(raw, 4096);
  for (const chunk of chunks) {
    if (inputQueue.length >= MAX_PENDING_CHUNKS) {
      toast.push("warn", t("terminal.deliveryStatus"), "输入队列已满，请稍候再输入。");
      break;
    }
    inputQueue.push(chunk);
  }
  pendingQueueLength.value = inputQueue.length;
  void flushInputQueue();
}

function sendLine(): void {
  if (!interactiveReady.value || !lineInput.value) return;
  enqueueTerminalInput(`${lineInput.value}\r`);
  lineInput.value = "";
}

function scheduleResizeSync(): void {
  if (!term || !fitAddon) return;
  fitAddon.fit();
  if (!canResize.value || !isRunningOwnedSession.value || !activeSessionId.value) return;

  if (resizeDebounce) clearTimeout(resizeDebounce);
  resizeDebounce = setTimeout(() => {
    const sid = activeSessionId.value;
    if (!term || !sid || !isRunningOwnedSession.value) return;
    const columns = Math.max(20, Math.min(500, term.cols));
    const rows = Math.max(5, Math.min(200, term.rows));
    void connection
      .getClient()
      .resizeTerminal(
        instanceId.value,
        { sessionId: sid, columns, rows, confirmed: true },
        newIdempotencyKey(),
      )
      .catch(() => undefined);
  }, 250);
}

function initTerminal(): void {
  if (!containerRef.value) return;
  term = new Terminal({
    documentOverride: terminalDocument(document),
    cursorBlink: true,
    convertEol: false,
    scrollback: 5000,
    fontSize: 13,
    fontFamily: '"Cascadia Code", "JetBrains Mono", Consolas, monospace',
    theme: {
      background: "#0B0F17",
      foreground: "#E7EDF8",
      cursor: "#8AA2FF",
      selectionBackground: "rgba(116, 143, 252, 0.35)",
      black: "#111622",
      brightBlack: "#64748B",
      red: "#F87171",
      green: "#4ADE80",
      yellow: "#FBBF24",
      blue: "#7AA2FF",
      magenta: "#C084FC",
      cyan: "#2DD4BF",
      white: "#E2E8F0",
    },
  });
  fitAddon = new FitAddon();
  searchAddon = new SearchAddon();
  term.loadAddon(fitAddon);
  term.loadAddon(searchAddon);
  term.open(containerRef.value);
  fitAddon.fit();

  term.onData((data) => {
    if (interactiveReady.value) {
      enqueueTerminalInput(data);
    }
  });

  // Smart scroll tracking via both xterm onScroll and DOM .xterm-viewport scroll/wheel
  term.onScroll(() => {
    handleUserScroll();
  });

  viewportEl = containerRef.value.querySelector<HTMLElement>(".xterm-viewport");
  if (viewportEl) {
    viewportEl.addEventListener("scroll", handleUserScroll, { passive: true });
    viewportEl.addEventListener("wheel", (evt) => {
      if (evt.deltaY < 0 && autoScroll.value) {
        userScrolledUp.value = true;
      }
    }, { passive: true });
  }

  if (typeof ResizeObserver !== "undefined") {
    resizeObserver = new ResizeObserver(() => {
      scheduleResizeSync();
    });
    resizeObserver.observe(containerRef.value);
  }
}

function startLogLoop(): void {
  if (!canReadLogs.value || !instanceId.value) return;
  pollLoopAbort?.abort();
  const controller = new AbortController();
  pollLoopAbort = controller;
  const client = connection.getClient(controller.signal);

  void (async () => {
    let lastObservedSession: string | null = null;
    while (!controller.signal.aborted) {
      try {
        const proc = await client.instanceProcess(instanceId.value);
        if (controller.signal.aborted) break;
        processInfo.value = proc;
        const nextSession = proc.state === "running" ? proc.sessionId : null;
        if (lastObservedSession !== null && nextSession !== lastObservedSession) {
          clearInputQueue();
          inputUnlocked.value = false;
          sessionChanged.value = true;
          term?.writeln("\r\n\x1b[33m--- [Tsukimi] 进程会话已切换 ---\x1b[0m");
        }
        lastObservedSession = nextSession;
        activeSessionId.value = nextSession;

        const page = await client.instanceLogs(instanceId.value, { after: logCursor, limit: 64 });
        if (controller.signal.aborted) break;
        if (page.gap) {
          gapNotice.value = page.earliestSeq;
        }
        logCursor = page.cursor;
        if (page.items.length > 0) {
          const joined = page.items.map((entry) => entry.text).join("");
          bufferedPlainText = (bufferedPlainText + joined).slice(-MAX_BUFFERED_TEXT);
          const shouldStick = autoScroll.value && !userScrolledUp.value;
          const prevScrollTop = viewportEl?.scrollTop ?? 0;

          if (term) {
            term.write(joined, () => {
              if (shouldStick) {
                programmaticScroll = true;
                term?.scrollToBottom();
                requestAnimationFrame(() => {
                  programmaticScroll = false;
                });
              } else if (viewportEl) {
                // Keep viewport pinned at user's reading position
                programmaticScroll = true;
                viewportEl.scrollTop = prevScrollTop;
                requestAnimationFrame(() => {
                  programmaticScroll = false;
                });
              }
            });
          }
          if (!shouldStick) {
            unreadLines.value += page.items.length;
          }
        }
        error.value = null;
        const delayMs = connection.kind === "custom-test" ? 60000 : page.hasMore ? 50 : 450;
        await new Promise<void>((resolve) => {
          const timer = setTimeout(resolve, delayMs);
          controller.signal.addEventListener(
            "abort",
            () => {
              clearTimeout(timer);
              resolve();
            },
            { once: true },
          );
        });
      } catch (err) {
        if (controller.signal.aborted) break;
        error.value = err;
        clearInputQueue();
        await new Promise<void>((resolve) => {
          const timer = setTimeout(resolve, 2000);
          controller.signal.addEventListener(
            "abort",
            () => {
              clearTimeout(timer);
              resolve();
            },
            { once: true },
          );
        });
      }
    }
  })();
}

function findNext(): void {
  if (searchQuery.value) {
    searchAddon?.findNext(searchQuery.value);
  }
}

function findPrevious(): void {
  if (searchQuery.value) {
    searchAddon?.findPrevious(searchQuery.value);
  }
}

async function copySelection(): Promise<void> {
  const selection = term?.getSelection() ?? "";
  if (!selection) return;
  try {
    await navigator.clipboard.writeText(selection);
    toast.push("ok", t("actions.copied"));
  } catch {
    // Ignore clipboard error
  }
}

function exportLogs(): void {
  const blob = new Blob([bufferedPlainText], { type: "text/plain;charset=utf-8" });
  const url = URL.createObjectURL(blob);
  const link = document.createElement("a");
  link.href = url;
  link.download = `tsukimi-${instanceId.value.slice(0, 8)}-logs.txt`;
  link.click();
  URL.revokeObjectURL(url);
}

function clearViewport(): void {
  term?.clear();
  bufferedPlainText = "";
  unreadLines.value = 0;
  userScrolledUp.value = false;
}

function unlockInputDirect(): void {
  if (!isRunningOwnedSession.value) return;
  inputUnlocked.value = true;
  sessionChanged.value = false;
  scheduleResizeSync();
  term?.focus();
}

watch(instanceId, () => {
  logCursor = 0;
  bufferedPlainText = "";
  clearInputQueue();
  inputUnlocked.value = false;
  userScrolledUp.value = false;
  unreadLines.value = 0;
  gapNotice.value = null;
  sessionChanged.value = false;
  term?.reset();
  startLogLoop();
});

onMounted(() => {
  initTerminal();
  startLogLoop();
});

onBeforeUnmount(() => {
  pollLoopAbort?.abort();
  if (resizeDebounce) clearTimeout(resizeDebounce);
  if (viewportEl) {
    viewportEl.removeEventListener("scroll", handleUserScroll);
  }
  resizeObserver?.disconnect();
  term?.dispose();
});
</script>

<template>
  <div class="page-shell">
    <header class="page-header">
      <div class="page-header-main">
        <h2 class="page-title">{{ t("terminal.title") }}</h2>
        <p class="page-subtitle">{{ t("terminal.subtitle") }}</p>
      </div>
      <div class="page-actions">
        <StatusBadge :status="processInfo?.state ?? 'unknown'" />
        <span v-if="activeSessionId" class="badge mono">
          session:{{ formatShortId(activeSessionId) }}
        </span>
      </div>
    </header>

    <ErrorBanner v-if="error" :error="error" />

    <CapabilityGate capability="instance.logs">
      <div v-if="gapNotice !== null" class="banner banner-warn" role="status">
        <AlertTriangle :size="15" class="banner-icon" aria-hidden="true" />
        <div class="banner-body">
          <span class="banner-text">{{ t("terminal.gapWarning", { earliest: gapNotice }) }}</span>
        </div>
      </div>

      <div v-if="hasTailLost" class="banner banner-warn" role="status">
        <AlertTriangle :size="15" class="banner-icon" aria-hidden="true" />
        <div class="banner-body">
          <span class="banner-text">{{ t("terminal.tailLostWarning") }}</span>
        </div>
      </div>

      <div v-if="sessionChanged" class="banner banner-info" role="status">
        <div class="banner-body">
          <span class="banner-text">{{ t("terminal.sessionChangedNotice") }}</span>
        </div>
      </div>

      <!-- Terminal Toolbar -->
      <div class="panel terminal-panel">
        <div class="terminal-toolbar">
          <div class="row-wrap">
            <UiTooltip
              v-if="canSendInput && !inputUnlocked"
              :text="!isRunningOwnedSession ? t('terminal.stopInstanceDisabledInput') : undefined"
            >
              <button
                type="button"
                class="btn btn-sm btn-soft"
                :disabled="!isRunningOwnedSession"
                @click="unlockInputDirect"
              >
                <Unlock :size="13" aria-hidden="true" />
                {{ t("terminal.enableInput") }}
              </button>
            </UiTooltip>
            <button
              v-else-if="canSendInput && inputUnlocked"
              type="button"
              class="btn btn-sm btn-danger"
              @click="inputUnlocked = false; clearInputQueue()"
            >
              <Lock :size="13" aria-hidden="true" />
              {{ t("terminal.disableInput") }}
            </button>

            <button
              type="button"
              class="btn btn-sm"
              :class="effectiveAutoScroll ? 'btn-soft' : ''"
              @click="toggleAutoScroll"
            >
              <Play v-if="effectiveAutoScroll" :size="13" aria-hidden="true" />
              <Pause v-else :size="13" aria-hidden="true" />
              {{
                effectiveAutoScroll
                  ? t("terminal.autoScroll")
                  : userScrolledUp
                    ? t("terminal.autoScrollPausedByUser")
                    : t("terminal.pauseScroll")
              }}
            </button>

            <button type="button" class="btn btn-sm btn-ghost" @click="copySelection">
              <Copy :size="13" aria-hidden="true" />
              {{ t("actions.copy") }}
            </button>
            <button type="button" class="btn btn-sm btn-ghost" @click="exportLogs">
              <Download :size="13" aria-hidden="true" />
              {{ t("terminal.exportLogs") }}
            </button>
            <button type="button" class="btn btn-sm btn-ghost" @click="clearViewport">
              <Trash2 :size="13" aria-hidden="true" />
              {{ t("terminal.clearView") }}
            </button>
          </div>

          <div class="row">
            <div class="terminal-search">
              <Search :size="13" class="text-muted" aria-hidden="true" />
              <input
                v-model="searchQuery"
                type="search"
                class="terminal-search-input"
                :placeholder="t('terminal.searchPlaceholder')"
                @keydown.enter.exact="findNext"
                @keydown.shift.enter="findPrevious"
              />
            </div>
          </div>
        </div>

        <!-- Input Auth Banner -->
        <div
          class="terminal-auth-strip text-xs"
          :class="interactiveReady ? 'unlocked' : 'locked'"
        >
          <span v-if="!canSendInput">{{ t("terminal.readOnlyFallback") }}</span>
          <span v-else-if="interactiveReady">
            {{ t("terminal.inputUnlockedBanner", { session: formatShortId(activeSessionId) }) }}
          </span>
          <span v-else>{{ t("terminal.inputLockedHint") }}</span>

          <div v-if="lastReceipt || pendingQueueLength > 0" class="row">
            <span v-if="pendingQueueLength > 0" class="badge badge-info tabular">
              queue: {{ pendingQueueLength }}
            </span>
            <StatusBadge
              v-if="lastReceipt"
              :status="lastReceipt.deliveryState"
              :label="`${t('terminal.deliveryStatus')}: ${t('status.' + lastReceipt.deliveryState)}${lastReceipt.errorCode ? ` (${lastReceipt.errorCode})` : ''}`"
            />
          </div>
        </div>

        <!-- xterm.js Canvas with smart "Jump to bottom" floating pill -->
        <div class="terminal-canvas-wrap">
          <div ref="containerRef" class="terminal-canvas" />
          <Transition name="fade-slide">
            <button
              v-if="userScrolledUp || !autoScroll"
              type="button"
              class="btn btn-sm btn-primary terminal-jump-btn"
              @click="scrollToBottomAndResume"
            >
              <ArrowDown :size="13" aria-hidden="true" />
              <span>{{ t("terminal.jumpToBottom") }}</span>
              <span v-if="unreadLines > 0" class="pill-tab-count">
                {{ t("terminal.newLinesCount", { n: unreadLines }) }}
              </span>
            </button>
          </Transition>
        </div>

        <!-- Explicit Line Input Bar (Touch / Paste Friendly) -->
        <form
          v-if="interactiveReady"
          class="terminal-input-bar"
          @submit.prevent="sendLine"
        >
          <input
            v-model="lineInput"
            type="text"
            class="input mono"
            :placeholder="t('terminal.sendLinePlaceholder')"
            autocomplete="off"
            spellcheck="false"
          />
          <button type="submit" class="btn btn-primary" :disabled="!lineInput">
            <Send :size="13" aria-hidden="true" />
            {{ t("terminal.sendLineBtn") }}
          </button>
        </form>
      </div>
    </CapabilityGate>
  </div>
</template>

<style scoped>
.terminal-panel {
  overflow: hidden;
  display: flex;
  flex-direction: column;
}

.terminal-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 10px 12px;
  border-bottom: 1px solid var(--border-subtle);
  flex-wrap: wrap;
}

.terminal-search {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 28px;
  padding: 0 8px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-default);
  background: var(--bg-inset);
}

.terminal-search-input {
  border: 0;
  background: transparent;
  outline: none;
  font-size: 12.5px;
  width: 160px;
}

.terminal-auth-strip {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 7px 12px;
  border-bottom: 1px solid var(--border-subtle);
  flex-wrap: wrap;
}

.terminal-auth-strip.locked {
  background: var(--bg-surface-subtle);
  color: var(--text-secondary);
}

.terminal-auth-strip.unlocked {
  background: var(--status-warn-bg);
  color: var(--status-warn);
}

.terminal-canvas-wrap {
  position: relative;
}

.terminal-canvas {
  height: 480px;
  width: 100%;
  background: var(--terminal-bg);
  padding: 8px;
}

.terminal-jump-btn {
  position: absolute;
  right: 20px;
  bottom: 16px;
  z-index: 10;
  border-radius: var(--radius-pill);
  box-shadow: var(--shadow-md);
}

.terminal-input-bar {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 10px 12px;
  border-top: 1px solid var(--border-subtle);
  background: var(--bg-surface-subtle);
}
</style>
