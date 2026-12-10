import { readFile, rename, writeFile } from "node:fs/promises";
import { setTimeout as sleep } from "node:timers/promises";

const stateFile = new URL("state.json", import.meta.url);
const read = async () => JSON.parse(await readFile(stateFile, "utf8"));

export async function supportGuoba() {
  return {
    pluginInfo: { name: "not-the-authorized-id", title: "Live test support", description: "<img src=x>", link: "https://example.org/docs" },
    configInfo: {
      async schemas() {
        return [
          { component: "SOFT_GROUP_BEGIN", label: "Main" },
          { field: "enabled", component: "Switch", defaultValue: true },
          { field: "base.engine", component: "Select", componentProps: {
            async options({ formModel }) { await sleep(5); return [{ label: "Available", value: formModel.enabled ? "online" : "local" }]; },
          }, dependsOn: ["enabled"] },
          { field: "caption", component: "Input", dependsOn: ["enabled"], ifShow: ({ model }) => model.enabled,
            required: async ({ values }) => values.enabled, validator: async (value, { values, Result }) =>
              values.enabled && value?.startsWith("ok-") ? Result.ok() : Result.error("internal callback detail"),
            helpLink: "javascript:blocked", componentProps: { maxLength: 64 } },
          { field: "note", component: "InputTextArea", bottomHelpMessage: "plain\ntext" },
          { field: "proxyUrl", component: "Input" },
          { field: "amount", component: "InputNumber", componentProps: { min: 1, max: 20, step: 1 } },
          { field: "settings.password", component: "InputPassword", defaultValue: "fixture-secret-default" },
          { field: "nested", component: "Object" },
          { field: "object", component: "Object" },
          { field: "items", component: "Array" },
          { field: "theme", component: "ColorPicker" },
          { field: "ratio", component: "Slider", componentProps: { min: 0, max: 10, step: 0.25 } },
          { field: "date", component: "DatePicker", componentProps: { valueFormat: "YYYY-MM-DD" } },
          { field: "radio", component: "RadioGroup", componentProps: { options: [{ label: "One", value: 1 }, { label: "Two", value: 2 }] } },
          { field: "multi", component: "Select", componentProps: { mode: "multiple", options: [{ label: "One", value: 1 }, { label: "Two", value: 2 }] } },
          { field: "unknown", component: "CustomComponent" },
          { field: "clientOnly", component: "Input", render: () => { throw new Error("must never execute"); } },
        ];
      },
      async getConfigData() { return read(); },
      async setConfigData(changes, { Result }) {
        if (changes.note === "result.error") return Result.error(401, "fixture-secret-error");
        if (changes.note === "throw") throw new Error("fixture-secret-error");
        if (changes.note === "timeout") await sleep(4600);
        const state = await read();
        for (const [field, value] of Object.entries(changes)) {
          if (field === "base.engine") state.base.engine = value;
          else if (field === "settings.password") state.settings.password = value;
          else state[field] = value;
        }
        const pending = new URL("state.pending.json", import.meta.url);
        await writeFile(pending, JSON.stringify(state), { flag: "wx" });
        await rename(pending, stateFile);
        return Result.ok({ notPublic: "fixture-secret-result" });
      },
    },
  };
}
