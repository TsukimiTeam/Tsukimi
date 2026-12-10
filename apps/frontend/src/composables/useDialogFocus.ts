import { nextTick, onScopeDispose, watch, type Ref } from "vue";

const stack: symbol[] = [];

/** A single focus/keyboard policy for teleported dialogs, including nested dialogs. */
export function useDialogFocus(open: () => boolean, panel: Ref<HTMLElement | null>, close: () => void): void {
  const identity = Symbol("dialog");
  let previous: HTMLElement | null = null;
  const focusable = () => [...(panel.value?.querySelectorAll<HTMLElement>(
    'button:not(:disabled), a[href], input:not(:disabled), select:not(:disabled), textarea:not(:disabled), [tabindex="0"]',
  ) ?? [])].filter((el) => !el.closest('[hidden], [inert], [aria-hidden="true"], details:not([open])') && el.getAttribute("type") !== "hidden");

  function keydown(event: KeyboardEvent): void {
    if (!open() || stack.at(-1) !== identity) return;
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopImmediatePropagation();
      close();
    } else if (event.key === "Tab") {
      const items = focusable();
      const first = items[0] ?? panel.value;
      const last = items.at(-1) ?? panel.value;
      if (!panel.value?.contains(document.activeElement) ||
          (event.shiftKey ? document.activeElement === first : document.activeElement === last) ||
          items.length === 0) {
        event.preventDefault();
        (event.shiftKey ? last : first)?.focus();
      }
    }
  }

  function release(): void {
    const index = stack.indexOf(identity);
    const wasTop = index >= 0 && index === stack.length - 1;
    if (index >= 0) stack.splice(index, 1);
    document.removeEventListener("keydown", keydown, true);
    if (wasTop && previous?.isConnected) previous.focus();
    previous = null;
  }

  watch(open, async (value) => {
    if (!value) { release(); return; }
    previous = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    stack.push(identity);
    document.addEventListener("keydown", keydown, true);
    await nextTick();
    if (open() && stack.at(-1) === identity) (focusable()[0] ?? panel.value)?.focus();
  }, { immediate: true, flush: "post" });
  onScopeDispose(release);
}
