import { flushPromises, mount } from "@vue/test-utils";
import { defineComponent, ref } from "vue";
import { expect, it } from "vitest";
import { useDialogFocus } from "@/composables/useDialogFocus";

it("traps Tab in the top dialog and restores nested focus on Escape", async () => {
  const Dialog = defineComponent({
    props: { open: Boolean }, emits: ["close"],
    setup(props, { emit }) {
      const panel = ref<HTMLElement | null>(null);
      useDialogFocus(() => props.open, panel, () => emit("close"));
      return { panel };
    }, template: '<section v-if="open" ref="panel" tabindex="-1"><button>first</button><button>last</button></section>',
  });
  const launcher = document.createElement("button"); document.body.append(launcher); launcher.focus();
  const parent = mount(Dialog, { attachTo: document.body, props: { open: true } });
  await flushPromises();
  const first = parent.findAll("button")[0]!.element;
  const last = parent.findAll("button")[1]!.element;
  expect(document.activeElement).toBe(first);
  last.focus();
  document.dispatchEvent(new KeyboardEvent("keydown", { key: "Tab", bubbles: true, cancelable: true }));
  expect(document.activeElement).toBe(first);
  const child = mount(Dialog, { attachTo: document.body, props: { open: true } });
  await flushPromises();
  document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
  expect(child.emitted("close")).toHaveLength(1);
  expect(parent.emitted("close")).toBeUndefined();
  await child.setProps({ open: false });
  expect(document.activeElement).toBe(first);
  await parent.setProps({ open: false });
  expect(document.activeElement).toBe(launcher);
  child.unmount(); parent.unmount(); launcher.remove();
});
