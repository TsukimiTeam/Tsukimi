import { onScopeDispose, watch } from "vue";
import { useConnectionStore } from "@/stores/connection";

/** Stops observing on navigation/session change; never cancels an accepted backend task. */
export function useOperationScope() {
  const connection = useConnectionStore();
  const scope = connection.scopeKey;
  const controller = new AbortController();
  const isCurrent = () => !controller.signal.aborted && connection.scopeKey === scope;
  const assertCurrent = () => {
    if (!isCurrent()) throw new DOMException("Operation observation ended", "AbortError");
  };
  watch(() => connection.scopeKey, () => controller.abort(), { flush: "sync" });
  onScopeDispose(() => controller.abort());
  return { signal: controller.signal, isCurrent, assertCurrent };
}
