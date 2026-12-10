import { computed, ref, shallowRef } from "vue";
import { defineStore } from "pinia";
import type { PluginProtectionFinding, PluginProtectionAction } from "@tsukimi/types";
import { useConnectionStore } from "./connection";
import { newIdempotencyKey } from "@/utils/format";

export type ProtectionAction = PluginProtectionAction["action"];

export function actionsFor(finding: PluginProtectionFinding): ProtectionAction[] {
  if (finding.withdrawn) return finding.state === "quarantined" ? ["acknowledge", "restore"] : ["acknowledge"];
  if (finding.state === "waiting_for_stop") return ["acknowledge", "stop_and_quarantine"];
  if (finding.path.startsWith("plugins/") && ["detected", "manual_review"].includes(finding.state)) {
    return ["acknowledge", "quarantine"];
  }
  return ["acknowledge"];
}

export const useProtectionStore = defineStore("plugin-protection", () => {
  const connection = useConnectionStore();
  const enabled = computed(() => connection.isLocalIpc && connection.syncState === "live" && connection.hasCapability("plugins.protection"));
  const automatic = ref<boolean | null>(null);
  const configured = ref(false);
  const items = shallowRef<PluginProtectionFinding[]>([]);
  const selected = ref<string | null>(null);
  const error = shallowRef<unknown>(null);
  const busy = ref(false);
  let revision = 0;

  const current = computed(() => items.value.find(f => f.id === selected.value) ?? items.value.find(f => !f.acknowledged));

  async function refresh() {
    const generation = ++revision;
    if (!enabled.value) {
      items.value = []; selected.value = null; automatic.value = null; configured.value = false; error.value = null;
      return;
    }
    const client = connection.getClient();
    try {
      const found: PluginProtectionFinding[] = [];
      let cursor = 0;
      for (;;) {
        const page = await client.pluginProtection({ after: cursor, limit: 10 });
        if (generation !== revision || !enabled.value) return;
        if (!page.hasMore) {
          found.push(...page.items);
          items.value = found.sort((a,b) => b.updatedAt-a.updatedAt || a.id.localeCompare(b.id));
          automatic.value = page.automatic;
          configured.value = page.registryConfigured;
          error.value = null;
          break;
        }
        if (page.cursor <= cursor) throw new Error("PROTECTION_CURSOR_INVALID");
        found.push(...page.items);
        cursor = page.cursor;
      }
    } catch (cause) {
      if (generation === revision && enabled.value) error.value = cause;
    }
  }

  async function changeAutomatic(value: boolean) {
    if (busy.value || !enabled.value) return;
    busy.value = true;
    try {
      await connection.getClient().updatePluginProtection({ automatic: value }, newIdempotencyKey());
      await refresh();
    } catch (cause) { if (enabled.value) error.value = cause; }
    finally { busy.value = false; }
  }

  async function act(finding: PluginProtectionFinding, action: ProtectionAction) {
    if (busy.value || !enabled.value) return;
    busy.value = true;
    try {
      await connection.getClient().pluginProtectionAction({ id: finding.id, action, confirmed: true }, newIdempotencyKey());
      selected.value = null;
      await refresh();
    } catch (cause) { if (enabled.value) error.value = cause; }
    finally { busy.value = false; }
  }

  return { enabled, automatic, configured, items, selected, current, error, busy, refresh, changeAutomatic, act };
});
