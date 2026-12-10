import { describe, expect, it, vi } from "vitest";
import { mount } from "@vue/test-utils";
import { createPinia, setActivePinia } from "pinia";
import type { GuobaConfig, GuobaForm, Task } from "@tsukimi/types";
import { i18n } from "@/i18n";
import StatusBadge from "@/components/ui/StatusBadge.vue";
import CapabilityGate from "@/components/ui/CapabilityGate.vue";
import TaskProgressCard from "@/components/ui/TaskProgressCard.vue";
import ConfirmModal from "@/components/ui/ConfirmModal.vue";
import SparklineChart from "@/components/ui/SparklineChart.vue";
import GuobaDynamicForm from "@/components/config/GuobaDynamicForm.vue";
import { useConnectionStore } from "@/stores/connection";

function globalPlugins() {
  const pinia = createPinia();
  setActivePinia(pinia);
  return { pinia, plugins: [pinia, i18n] };
}

describe("Core UI primitives", () => {
  it("StatusBadge uses dashed border for unknown/unsupported and solid for running", () => {
    const { plugins } = globalPlugins();
    const unknownWrapper = mount(StatusBadge, {
      props: { status: "unknown" },
      global: { plugins },
    });
    expect(unknownWrapper.find(".badge").classes()).toContain("badge-dashed");

    const runningWrapper = mount(StatusBadge, {
      props: { status: "running" },
      global: { plugins },
    });
    expect(runningWrapper.find(".badge").classes()).toContain("badge-ok");
    expect(runningWrapper.find(".badge").classes()).not.toContain("badge-dashed");
  });

  it("CapabilityGate renders slot when available and degrades honestly when unsupported", () => {
    const { plugins } = globalPlugins();
    const conn = useConnectionStore();
    conn.capabilities = [
      { id: "plugins.catalog", status: "available" },
      { id: "accounts.login", status: "unsupported", reason: "requires_authenticated_current_user_ipc" },
    ];

    const ok = mount(CapabilityGate, {
      props: { capability: "plugins.catalog" },
      slots: { default: "<div class='inside'>Live Content</div>" },
      global: { plugins },
    });
    expect(ok.find(".inside").exists()).toBe(true);

    const blocked = mount(CapabilityGate, {
      props: { capability: "accounts.login" },
      slots: { default: "<div class='inside'>Live Content</div>" },
      global: { plugins },
    });
    expect(blocked.find(".inside").exists()).toBe(false);
    expect(blocked.text()).toContain("accounts.login");
  });

  it("TaskProgressCard never fakes percentage when totalBytes is null and blocks non-retryable lifecycle tasks", () => {
    const { plugins } = globalPlugins();
    const unknownTotalTask: Task = {
      id: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
      index: 1,
      kind: "runtime.install",
      state: "running",
      attempt: 1,
      retryOf: null,
      resource: "runtime:node",
      progress: { completed: 0, total: 0, unit: "bytes", stage: "downloading", bytes: 4096, totalBytes: null },
      createdAt: 1700000000000,
      updatedAt: 1700000001000,
      result: null,
      error: null,
    };

    const running = mount(TaskProgressCard, {
      props: { task: unknownTotalTask, canCancel: true, canRetry: true },
      global: { plugins },
    });
    expect(running.find(".progress-fill-indeterminate").exists()).toBe(true);
    expect(running.text()).not.toContain("%");

    const failedConfigTask: Task = {
      ...unknownTotalTask,
      kind: "instance.configEdit",
      state: "failed",
      error: { code: "NETWORK_TIMEOUT", message: "Timed out", retryable: true },
    };
    const nonRetryable = mount(TaskProgressCard, {
      props: { task: failedConfigTask, canCancel: true, canRetry: true },
      global: { plugins },
    });
    // Sensitive configEdit task must NOT expose generic retry button
    expect(nonRetryable.findAll("button").some((b) => b.text().includes("Retry") || b.text().includes("重试"))).toBe(false);
    // Network failure exposes network troubleshooting button
    expect(nonRetryable.text()).toContain("NETWORK_TIMEOUT");
  });

  it("ConfirmModal enforces danger checkbox, separate sensitive consent, and confirmation phrase", async () => {
    const { plugins } = globalPlugins();
    const wrapper = mount(ConfirmModal, {
      props: {
        open: true,
        title: "Forget Instance",
        danger: true,
        requireSensitiveConsent: true,
        requirePhrase: "DELETE-ME",
      },
      global: { plugins, stubs: { Teleport: true } },
    });

    const confirmBtn = () => wrapper.findAll(".modal-footer button").at(1)!;
    expect((confirmBtn().element as HTMLButtonElement).disabled).toBe(true);

    const checkboxes = wrapper.findAll('input[type="checkbox"]');
    expect(checkboxes.length).toBe(2);
    await checkboxes[0]!.setValue(true);
    expect((confirmBtn().element as HTMLButtonElement).disabled).toBe(true);

    await checkboxes[1]!.setValue(true);
    expect((confirmBtn().element as HTMLButtonElement).disabled).toBe(true);

    await wrapper.find('input[type="text"]').setValue("DELETE-ME");
    expect((confirmBtn().element as HTMLButtonElement).disabled).toBe(false);

    await confirmBtn().trigger("click");
    expect(wrapper.emitted("confirm")?.[0]).toEqual([{ confirmedSensitive: true }]);
  });

  it("SparklineChart splits paths on null/stale gaps instead of drawing fake zeros", () => {
    const wrapper = mount(SparklineChart, {
      props: {
        points: [
          { timestamp: 1, value: 10 },
          { timestamp: 2, value: 20 },
          { timestamp: 3, value: null },
          { timestamp: 4, value: 30 },
          { timestamp: 5, value: 40 },
        ],
      },
    });
    // Two separate line segments separated by the null gap
    expect(wrapper.findAll(".sparkline-line").length).toBe(2);
    expect(wrapper.text()).toContain("1 gaps");
  });
});

describe("GuobaDynamicForm contract compliance", () => {
  it("omits untouched masked secrets, supports dynamic options, and degrades unsupported controls safely", async () => {
    const { plugins } = globalPlugins();
    const form: GuobaForm = {
      version: 1,
      plugin: { id: "sample-plugin", title: "Sample Plugin", description: "<b>No HTML</b>", link: null },
      writable: true,
      fields: [
        {
          id: null,
          component: "group",
          label: "General",
          description: null,
          link: null,
          defaultValue: null,
          sensitive: false,
          readOnly: false,
          visible: true,
          required: false,
          options: null,
          dynamic: [],
          dependsOn: [],
          constraints: { min: null, max: null, step: null, minLength: null, maxLength: null },
          unsupportedReason: null,
        },
        {
          id: "prefix",
          component: "input",
          label: "Prefix",
          description: null,
          link: null,
          defaultValue: "#",
          sensitive: false,
          readOnly: false,
          visible: true,
          required: true,
          options: null,
          dynamic: [],
          dependsOn: [],
          constraints: { min: null, max: null, step: null, minLength: 1, maxLength: 8 },
          unsupportedReason: null,
        },
        {
          id: "apiSecret",
          component: "password",
          label: "API Secret",
          description: null,
          link: null,
          defaultValue: null,
          sensitive: true,
          readOnly: false,
          visible: true,
          required: false,
          options: null,
          dynamic: [],
          dependsOn: [],
          constraints: { min: null, max: null, step: null, minLength: null, maxLength: null },
          unsupportedReason: null,
        },
        {
          id: "customWidget",
          component: "unsupported",
          label: "Custom Widget",
          description: null,
          link: null,
          defaultValue: null,
          sensitive: false,
          readOnly: true,
          visible: true,
          required: false,
          options: null,
          dynamic: [],
          dependsOn: [],
          constraints: { min: null, max: null, step: null, minLength: null, maxLength: null },
          unsupportedReason: "custom_render_slot_not_allowed",
        },
      ],
    };

    const config: GuobaConfig = {
      values: { prefix: "#" },
      masked: ["apiSecret"],
      revision: "a".repeat(64),
    };

    const resolveField = vi.fn(async () => []);
    const wrapper = mount(GuobaDynamicForm, {
      props: { form, config, resolveField },
      global: { plugins },
    });

    // No raw HTML rendering
    expect(wrapper.find("b").exists()).toBe(false);
    expect(wrapper.text()).toContain("<b>No HTML</b>");
    expect(wrapper.text()).toContain("custom_render_slot_not_allowed");

    // Edit only non-secret field -> apiSecret MUST be omitted from emitted changes
    await wrapper.find("#guoba-prefix").setValue("!");
    const saveBtn = wrapper.findAll("button").find((b) => b.text().includes("保存") || b.text().includes("Save"))!;
    await saveBtn.trigger("click");

    const emitted = wrapper.emitted("save")?.[0]?.[0] as {
      changes: Record<string, unknown>;
      hasSensitiveChanges: boolean;
    };
    expect(emitted.changes).toEqual({ prefix: "!" });
    expect(Object.hasOwn(emitted.changes, "apiSecret")).toBe(false);
    expect(emitted.hasSensitiveChanges).toBe(false);
  });
});
