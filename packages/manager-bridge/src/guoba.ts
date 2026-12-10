import * as guobaCrypto from "node:crypto";
import * as guobaFs from "node:fs";
import { registerHooks as guobaRegisterHooks } from "node:module";
import * as guobaPath from "node:path";
import { pathToFileURL as guobaFileUrl } from "node:url";

type GuobaRecord = Record<string, unknown>;
type GuobaScalar = string | number | boolean;
type GuobaValue = null | GuobaScalar | GuobaValue[] | { [key: string]: GuobaValue };
type GuobaValues = Record<string, GuobaValue>;
type GuobaMethod = "schema" | "read" | "validate" | "save" | "resolve";
type GuobaTarget = "options" | "visible" | "required" | "validator";
type GuobaGrant = { sha256: string; allowSecrets: boolean };
type GuobaCallback = (...args: unknown[]) => unknown;
type GuobaCode = "GUOBA_UNAUTHORIZED" | "GUOBA_UNSUPPORTED" | "GUOBA_SOURCE_CHANGED" | "GUOBA_FAILED" | "GUOBA_INVALID"
  | "GUOBA_CONFLICT" | "GUOBA_BUSY" | "GUOBA_TIMEOUT" | "GUOBA_SAVE_UNCERTAIN" | "GUOBA_LIMIT";
type GuobaOutcome = { ok: true; result: GuobaRecord } | { ok: false; error: { code: GuobaCode } };
type GuobaOption = { label: string; value: GuobaScalar; disabled: boolean };
type GuobaIssue = { field: string; code: string };

const GUOBA_FIELDS = 128;
const GUOBA_RESPONSE_BYTES = 58 * 1024;
const GUOBA_SOURCE_BYTES = 256 * 1024;
const GUOBA_TIME_MS = 3500;
const GUOBA_SHA = /^[a-f0-9]{64}$/;
const GUOBA_BLOCKED_KEYS = new Set(["__proto__", "constructor", "prototype"]);
const GUOBA_SECRET_WORD = /pass(?:word|phrase|wd)?|(?:^|[._-])pwd|secret|token|credential|private[_-]?key|api[_-]?key|cookie|authorization|jwt/i;
const GUOBA_MASK = /^(?:[*•●]{3,}|\[?(?:redacted|masked)\]?)$/i;

class GuobaFailure extends Error {
  constructor(readonly code: GuobaCode) { super(code); }
}

function guobaFail(code: GuobaCode): never { throw new GuobaFailure(code); }

function guobaObject(value: unknown): GuobaRecord | undefined {
  if (value === null || typeof value !== "object" || Array.isArray(value)) return;
  const prototype: unknown = Object.getPrototypeOf(value);
  if (prototype === Object.prototype || prototype === null) return value as GuobaRecord;
}

function guobaOwn(value: GuobaRecord | undefined, key: string): unknown {
  return value ? Object.getOwnPropertyDescriptor(value, key)?.value : undefined;
}

function guobaCallback(value: unknown): GuobaCallback | undefined {
  return typeof value === "function" ? value as GuobaCallback : undefined;
}

function guobaKeys(value: GuobaRecord | undefined, keys: readonly string[]): value is GuobaRecord {
  return !!value && Object.keys(value).length === keys.length && keys.every(key => Object.hasOwn(value, key));
}

function guobaId(value: unknown): value is string {
  return typeof value === "string" && /^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/.test(value) && !value.endsWith(".")
    && !/^(?:con|prn|aux|nul|com[0-9]|lpt[0-9])(?:\.|$)/i.test(value);
}

function guobaField(value: unknown): value is string {
  return typeof value === "string" && value.length <= 128 && /^[A-Za-z0-9_-]+(?:\.[A-Za-z0-9_-]+)*$/.test(value)
    && value.split(".").length <= 8 && value.split(".").every(key => !GUOBA_BLOCKED_KEYS.has(key));
}

export function guobaMethod(value: unknown): value is GuobaMethod {
  return value === "schema" || value === "read" || value === "validate" || value === "save" || value === "resolve";
}

function guobaTarget(value: unknown): value is GuobaTarget {
  return value === "options" || value === "visible" || value === "required" || value === "validator";
}

export function guobaGrants(raw: string | undefined): ReadonlyMap<string, GuobaGrant> {
  const grants = new Map<string, GuobaGrant>();
  if (!raw || Buffer.byteLength(raw) > 4096) return grants;
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed) || parsed.length > 16) return grants;
    const seen = new Set<string>();
    for (const item of parsed as unknown[]) {
      const value = guobaObject(item);
      if (!guobaKeys(value, ["pluginId", "sha256", "allowSecrets"])) return new Map();
      const { pluginId, sha256, allowSecrets } = value;
      if (!guobaId(pluginId) || seen.has(pluginId.toLowerCase()) || typeof sha256 !== "string" || !GUOBA_SHA.test(sha256)
        || typeof allowSecrets !== "boolean") return new Map();
      seen.add(pluginId.toLowerCase());
      grants.set(pluginId, { sha256, allowSecrets });
    }
  } catch {
    return new Map();
  }
  return grants;
}

function guobaPathEqual(left: string, right: string) {
  return process.platform === "win32" ? left.toLowerCase() === right.toLowerCase() : left === right;
}

function guobaIdentity(left: guobaFs.BigIntStats, right: guobaFs.BigIntStats) {
  return left.ino === right.ino && left.dev === right.dev && left.ino !== 0n;
}

function guobaVerified(frameworkRoot: string, pluginId: string, digest: string) {
  try {
    const root = guobaPath.resolve(frameworkRoot);
    const pluginFolder = guobaPath.join(root, "plugins", pluginId);
    const folders = [root, guobaPath.dirname(pluginFolder), pluginFolder];
    const statPath = (name: string) => guobaFs.lstatSync(name, { bigint: true });
    const isCanonical = (name: string) => guobaPathEqual(guobaFs.realpathSync.native(name), name);
    if (!guobaPathEqual(guobaFs.realpathSync.native(process.cwd()), root)) guobaFail("GUOBA_SOURCE_CHANGED");
    const identities = folders.map(folder => {
      const stat = statPath(folder);
      if (!stat.isDirectory() || !isCanonical(folder)) guobaFail("GUOBA_SOURCE_CHANGED");
      return { folder, stat };
    });
    const index = guobaPath.join(pluginFolder, "index.js");
    const git = guobaPath.join(pluginFolder, ".git");
    const indexStat = guobaFs.lstatSync(index, { throwIfNoEntry: false });
    const gitStat = guobaFs.lstatSync(git, { throwIfNoEntry: false });
    if (!(indexStat?.isFile() && isCanonical(index)) && !(gitStat?.isDirectory() && isCanonical(git))) guobaFail("GUOBA_UNSUPPORTED");
    const entry = guobaPath.join(pluginFolder, "guoba.support.js");
    const entryStat = statPath(entry);
    if (!entryStat.isFile() || entryStat.nlink !== 1n || !isCanonical(entry)) guobaFail("GUOBA_SOURCE_CHANGED");
    const descriptor = guobaFs.openSync(entry, guobaFs.constants.O_RDONLY | (guobaFs.constants.O_NOFOLLOW ?? 0) | (guobaFs.constants.O_NONBLOCK ?? 0));
    try {
      const stat = guobaFs.fstatSync(descriptor, { bigint: true });
      if (!stat.isFile() || stat.nlink !== 1n || !guobaIdentity(stat, entryStat)) guobaFail("GUOBA_SOURCE_CHANGED");
      if (stat.size <= 0n || stat.size > BigInt(GUOBA_SOURCE_BYTES)) guobaFail("GUOBA_LIMIT");
      const bytes = Buffer.alloc(Number(stat.size));
      let offset = 0;
      while (offset < bytes.length) {
        const count = guobaFs.readSync(descriptor, bytes, offset, bytes.length - offset, offset);
        if (!count) guobaFail("GUOBA_SOURCE_CHANGED");
        offset += count;
      }
      const after = guobaFs.fstatSync(descriptor, { bigint: true });
      if (after.size !== stat.size || after.mtimeNs !== stat.mtimeNs || after.ctimeNs !== stat.ctimeNs || after.nlink !== 1n
        || !guobaIdentity(statPath(entry), stat) || !isCanonical(entry)
        || identities.some(({ folder, stat }) => !guobaIdentity(statPath(folder), stat) || !isCanonical(folder))
        || guobaCrypto.createHash("sha256").update(bytes).digest("hex") !== digest) guobaFail("GUOBA_SOURCE_CHANGED");
      return { entry, bytes };
    } finally {
      guobaFs.closeSync(descriptor);
    }
  } catch (error) {
    if (error instanceof GuobaFailure) throw error;
    return guobaFail("GUOBA_SOURCE_CHANGED");
  }
}

async function guobaImport(verified: ReturnType<typeof guobaVerified>): Promise<GuobaCallback> {
  const url = guobaFileUrl(verified.entry);
  url.searchParams.set("tsukimiGuoba", guobaCrypto.randomBytes(16).toString("hex"));
  let loaded = false;
  const hook = guobaRegisterHooks({
    resolve(specifier, context, next) {
      if (specifier === url.href) return { url: url.href, format: "module", shortCircuit: true };
      return next(specifier, context);
    },
    load(specifier, context, next) {
      if (specifier === url.href) {
        loaded = true;
        return { format: "module", source: verified.bytes, shortCircuit: true };
      }
      return next(specifier, context);
    },
  });
  try {
    const module: unknown = await import(url.href);
    const callback = guobaCallback(guobaOwn(module as GuobaRecord, "supportGuoba"));
    if (!loaded || !callback) guobaFail("GUOBA_UNSUPPORTED");
    return callback;
  } finally {
    hook.deregister();
  }
}

function guobaText(value: unknown, maximum: number): string | null {
  if (typeof value !== "string" || !value || Buffer.byteLength(value) > maximum || /[<>\p{Cc}\p{Cf}]/u.test(value.replace(/[\t\n\r]/g, ""))) return null;
  return value;
}

function guobaLink(value: unknown) {
  if (typeof value !== "string" || !/^https:\/\/[^\s]+$/.test(value) || Buffer.byteLength(value) > 512) return null;
  try {
    const url = new URL(value);
    return url.protocol === "https:" && !url.username && !url.password && !/[@?#\s]/.test(url.href.slice(8)) && Buffer.byteLength(url.href) <= 512 ? url.href : null;
  } catch {
    return null;
  }
}

function guobaJson(value: unknown, depth = 0, budget = { nodes: 512, bytes: 16384 }): GuobaValue {
  if (--budget.nodes < 0 || depth > 6) return guobaFail("GUOBA_LIMIT");
  if (value === null || typeof value === "boolean") return value;
  if (typeof value === "number" && Number.isFinite(value)) return value;
  if (typeof value === "string") {
    if (Buffer.byteLength(value) > 4096 || (budget.bytes -= Buffer.byteLength(value)) < 0) return guobaFail("GUOBA_LIMIT");
    return value;
  }
  if (Array.isArray(value)) {
    if (value.length > 128) return guobaFail("GUOBA_LIMIT");
    return Array.from({ length: value.length }, (_, index) => guobaJson(guobaOwn(value as unknown as GuobaRecord, String(index)), depth + 1, budget));
  }
  const object = guobaObject(value);
  if (!object) return guobaFail("GUOBA_INVALID");
  const keys = Object.keys(object).sort();
  if (keys.length > 128) return guobaFail("GUOBA_LIMIT");
  return Object.fromEntries(keys.map(key => {
    if (!guobaField(key) || (budget.bytes -= Buffer.byteLength(key)) < 0) return guobaFail("GUOBA_INVALID");
    return [key, guobaJson(guobaOwn(object, key), depth + 1, budget)];
  }));
}

function guobaSensitiveTree(value: GuobaValue): boolean {
  if (typeof value === "string" && /^[a-z][a-z0-9+.-]*:\/\//i.test(value)) {
    try {
      const url = new URL(value);
      return !!(url.username || url.password || [...url.searchParams.keys()].some(key => GUOBA_SECRET_WORD.test(key)));
    } catch {
      return false;
    }
  }
  if (!value || typeof value !== "object") return false;
  if (Array.isArray(value)) return value.some(guobaSensitiveTree);
  return Object.entries(value).some(([key, child]) => GUOBA_SECRET_WORD.test(key) || guobaSensitiveTree(child));
}

function guobaNumber(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

function guobaBound(value: unknown): number | null {
  return typeof value === "number" && Number.isSafeInteger(value) && value >= 0 && value <= 4096 ? value : null;
}

function guobaOptions(value: unknown): GuobaOption[] {
  if (!Array.isArray(value) || value.length > 64) return guobaFail("GUOBA_UNSUPPORTED");
  const seen = new Set<GuobaScalar>();
  return Array.from({ length: value.length }, (_, index) => {
    const item = guobaObject(guobaOwn(value as unknown as GuobaRecord, String(index)));
    const option: unknown = guobaOwn(item, "value");
    const label = guobaText(guobaOwn(item, "label"), 240);
    if (!label || !(typeof option === "boolean" || guobaNumber(option) !== null || guobaText(option, 240))) return guobaFail("GUOBA_UNSUPPORTED");
    const scalar = option as GuobaScalar;
    if (seen.has(scalar)) return guobaFail("GUOBA_UNSUPPORTED");
    seen.add(scalar);
    return { label, value: scalar, disabled: guobaOwn(item, "disabled") === true };
  });
}

const GUOBA_COMPONENTS = {
  Input: "input", InputTextArea: "textarea", Textarea: "textarea", InputNumber: "number", InputPassword: "password",
  Switch: "switch", Checkbox: "switch", Select: "select", CheckboxGroup: "multi-select", RadioGroup: "radio", RadioButtonGroup: "radio",
  Array: "array", Object: "object", ColorPicker: "color", Slider: "slider", DatePicker: "date", Divider: "group", SOFT_GROUP_BEGIN: "group",
} as const;
type GuobaComponent = (typeof GUOBA_COMPONENTS)[keyof typeof GUOBA_COMPONENTS] | "unsupported";
type GuobaField = {
  id: string | null;
  component: GuobaComponent;
  label: string;
  description: string | null;
  link: string | null;
  defaultValue: GuobaValue;
  sensitive: boolean;
  readOnly: boolean;
  visible: boolean;
  required: boolean;
  options: GuobaOption[] | null;
  dynamic: GuobaTarget[];
  dependsOn: string[];
  constraints: { min: number | null; max: number | null; step: number | null; minLength: number | null; maxLength: number | null };
  unsupportedReason: string | null;
};
type GuobaControl = { field: GuobaField; callbacks: Partial<Record<GuobaTarget, GuobaCallback>>; ruleValidators: GuobaCallback[] };

function guobaControl(raw: unknown): GuobaControl {
  const schema = guobaObject(raw);
  if (!schema) return guobaFail("GUOBA_UNSUPPORTED");
  const original = guobaOwn(schema, "component");
  const id = guobaOwn(schema, "field");
  const props = guobaObject(guobaOwn(schema, "componentProps"));
  const validators: GuobaCallback[] = [];
  const callbacks: GuobaControl["callbacks"] = {};
  const options = guobaOwn(props, "options") ?? guobaOwn(schema, "options");
  const visible = [guobaOwn(schema, "show"), guobaOwn(schema, "ifShow"), guobaOwn(schema, "visible")].filter(value => value !== undefined);
  const required = guobaOwn(schema, "required");
  let component: GuobaComponent = typeof original === "string" && Object.hasOwn(GUOBA_COMPONENTS, original) ? GUOBA_COMPONENTS[original as keyof typeof GUOBA_COMPONENTS] : "unsupported";
  if (component === "select" && guobaOwn(props, "mode") === "multiple") component = "multi-select";
  if ((component === "group" && id !== undefined) || (component !== "group" && !guobaField(id))) return guobaFail("GUOBA_UNSUPPORTED");
  const sensitive = component === "password" || guobaOwn(schema, "sensitive") === true || typeof id === "string" && GUOBA_SECRET_WORD.test(id);
  const clientOnly = ["render", "slot", "renderComponentContent", "dynamicDisabled", "dynamicRules", "valueField"].some(key => guobaOwn(schema, key) !== undefined)
    || guobaCallback(guobaOwn(schema, "componentProps")) || guobaOwn(props, "api") !== undefined || guobaOwn(props, "onChange") !== undefined
    || (component === "select" && guobaOwn(props, "mode") !== undefined)
    || (component === "date" && guobaOwn(props, "valueFormat") !== undefined && guobaOwn(props, "valueFormat") !== "YYYY-MM-DD");
  let unsupportedReason = component === "unsupported" ? "custom_component" : clientOnly ? "client_only_behavior" : null;
  const optionFunction = guobaCallback(options);
  if (optionFunction) callbacks.options = optionFunction;
  if (visible.some(value => typeof value === "function")) callbacks.visible = async context => {
    for (const check of visible) {
      const callback = guobaCallback(check);
      const result: unknown = callback ? await callback(context) : check;
      if (typeof result !== "boolean") return guobaFail("GUOBA_UNSUPPORTED");
      if (!result) return false;
    }
    return true;
  };
  const requiredFunction = guobaCallback(required);
  if (requiredFunction) callbacks.required = requiredFunction;
  const validator = guobaCallback(guobaOwn(schema, "validator"));
  if (validator) callbacks.validator = validator;
  if (visible.some(value => typeof value !== "boolean" && typeof value !== "function") || required !== undefined && typeof required !== "boolean" && !requiredFunction
    || guobaOwn(schema, "validator") !== undefined && !validator) unsupportedReason ??= "client_only_behavior";
  const rules = guobaOwn(schema, "rules");
  let ruleRequired = false;
  if (rules !== undefined) {
    if (!Array.isArray(rules) || rules.length > 8) unsupportedReason ??= "unsupported_rule";
    else for (const value of rules as unknown[]) {
      const rule = guobaObject(value);
      if (!rule || Object.keys(rule).some(key => !["required", "validator", "message", "trigger"].includes(key))) { unsupportedReason ??= "unsupported_rule"; continue; }
      if (guobaOwn(rule, "required") === true) ruleRequired = true;
      const callback = guobaCallback(guobaOwn(rule, "validator"));
      if (callback) validators.push(callback);
      else if (guobaOwn(rule, "validator") !== undefined) unsupportedReason ??= "unsupported_rule";
    }
  }
  const rawDependencies = guobaOwn(schema, "dependsOn");
  let dependsOn: string[] = [];
  if (rawDependencies !== undefined) {
    if (Array.isArray(rawDependencies) && rawDependencies.length <= 16 && rawDependencies.every(guobaField)) dependsOn = [...new Set(rawDependencies)];
    else unsupportedReason ??= "unsupported_dependency";
  }
  const choice = component === "select" || component === "multi-select" || component === "radio";
  let safeOptions: GuobaOption[] | null = null;
  if (choice && sensitive) unsupportedReason ??= "sensitive_choice";
  else if (choice && !optionFunction) {
    try { safeOptions = guobaOptions(options); }
    catch { unsupportedReason ??= "unsupported_options"; }
  }
  const constraints = {
    min: guobaNumber(guobaOwn(props, "min")), max: guobaNumber(guobaOwn(props, "max")),
    step: guobaNumber(guobaOwn(props, "step")), minLength: guobaBound(guobaOwn(props, "minLength")), maxLength: guobaBound(guobaOwn(props, "maxLength")),
  };
  if (constraints.min !== null && constraints.max !== null && constraints.min > constraints.max || constraints.step !== null && constraints.step <= 0
    || constraints.minLength !== null && constraints.maxLength !== null && constraints.minLength > constraints.maxLength) unsupportedReason ??= "unsupported_constraints";
  let defaultValue: GuobaValue = null;
  if (!sensitive && !unsupportedReason && guobaOwn(schema, "defaultValue") !== undefined) {
    try {
      const value = guobaJson(guobaOwn(schema, "defaultValue"));
      if (!guobaSensitiveTree(value)) defaultValue = value;
    } catch {
      defaultValue = null;
    }
  }
  const description = [guobaText(guobaOwn(schema, "helpMessage"), 511), guobaText(guobaOwn(schema, "bottomHelpMessage"), 511)].filter(Boolean).join("\n") || null;
  return { callbacks, ruleValidators: validators, field: {
    id: typeof id === "string" ? id : null, component, label: guobaText(guobaOwn(schema, "label"), 240) ?? (typeof id === "string" ? id : "Group"),
    description,
    link: guobaLink(guobaOwn(schema, "helpLink")), defaultValue, sensitive,
    readOnly: !!unsupportedReason || guobaOwn(props, "disabled") === true || guobaOwn(props, "readonly") === true || guobaOwn(schema, "readOnly") === true,
    visible: !visible.includes(false), required: required === true || ruleRequired, options: safeOptions,
    dynamic: unsupportedReason ? [] : (["options", "visible", "required", "validator"] as const).filter(target => callbacks[target] || target === "validator" && validators.length),
    dependsOn, constraints, unsupportedReason,
  } };
}

class GuobaResult {
  constructor(readonly code: number, readonly result?: unknown, readonly message?: unknown) {}
  get isOk() { return this.code === 0; }
  static ok(result?: unknown, message?: unknown) { return new GuobaResult(0, result, message); }
  static error(reason?: unknown, detail?: unknown) {
    const code = typeof reason === "number" && Number.isSafeInteger(reason) && reason !== 0 ? reason : -1;
    return new GuobaResult(code, detail, typeof reason === "string" ? reason : undefined);
  }
}

type GuobaForm = { fields: GuobaControl[]; info: GuobaRecord; config: GuobaRecord; read: GuobaCallback; save: GuobaCallback | undefined };
type GuobaData = { raw: GuobaValues; values: GuobaValues; masked: string[]; nestedSecrets: Set<string>; revision: string };

async function guobaForm(support: GuobaCallback, check: () => void): Promise<GuobaForm> {
  check();
  const response = guobaObject(await support());
  const config = guobaObject(guobaOwn(response, "configInfo"));
  const info = guobaObject(guobaOwn(response, "pluginInfo")) ?? {};
  const read = guobaCallback(guobaOwn(config, "getConfigData"));
  const save = guobaCallback(guobaOwn(config, "setConfigData"));
  if (!config || !read) return guobaFail("GUOBA_UNSUPPORTED");
  const schemaSource = guobaOwn(config, "schemas");
  const schemaFunction = guobaCallback(schemaSource);
  check();
  const raw: unknown = schemaFunction ? await schemaFunction.call(config) : await schemaSource;
  if (!Array.isArray(raw) || raw.length > GUOBA_FIELDS) return guobaFail("GUOBA_UNSUPPORTED");
  const fields = raw.map(guobaControl);
  const ids = new Set<string>();
  for (const { field } of fields) {
    if (field.id !== null) {
      const id = field.id;
      if ([...ids].some(existing => existing === id || existing.startsWith(`${id}.`) || id.startsWith(`${existing}.`))) return guobaFail("GUOBA_UNSUPPORTED");
      ids.add(field.id);
    }
  }
  for (const { field } of fields) {
    if (field.dependsOn.some(id => id === field.id || !ids.has(id))) {
      field.readOnly = true;
      field.unsupportedReason ??= "unsupported_dependency";
      field.dynamic = [];
    }
  }
  return { fields, info, config, read, save };
}

function guobaReadField(object: GuobaRecord, id: string): unknown {
  if (Object.hasOwn(object, id)) return guobaOwn(object, id);
  let current: unknown = object;
  for (const segment of id.split(".")) current = guobaOwn(guobaObject(current), segment);
  return current;
}

async function guobaRead(form: GuobaForm, key: Buffer, pluginId: string, sha256: string, epoch: number, check: () => void): Promise<GuobaData> {
  check();
  const read = guobaObject(await form.read.call(form.config));
  if (!read) return guobaFail("GUOBA_UNSUPPORTED");
  const raw: GuobaValues = {};
  const values: GuobaValues = {};
  const masked: string[] = [];
  const nestedSecrets = new Set<string>();
  for (const { field } of form.fields) {
    const id = field.id;
    if (id === null || field.unsupportedReason) continue;
    const input = guobaReadField(read, id);
    if (input === undefined) continue;
    const value = guobaJson(input);
    raw[id] = value;
    if (guobaSensitiveTree(value)) nestedSecrets.add(id);
    if (field.sensitive || nestedSecrets.has(id)) masked.push(id);
    else values[id] = value;
  }
  const projection = Object.fromEntries(Object.entries(raw).sort(([left], [right]) => left < right ? -1 : left > right ? 1 : 0));
  const revision = guobaCrypto.createHmac("sha256", key).update(JSON.stringify([pluginId, sha256, epoch, form.fields.map(control => control.field), projection])).digest("hex");
  return { raw, values, masked, nestedSecrets, revision };
}

function guobaContext(id: string, values: GuobaValues) {
  const snapshot = Object.freeze(guobaJson(values, 0, { nodes: 2048, bytes: 40960 }));
  return Object.freeze({ field: id, values: snapshot, model: snapshot, formModel: snapshot, Result: GuobaResult });
}

async function guobaDynamic(control: GuobaControl, target: GuobaTarget, values: GuobaValues, input: GuobaValue | undefined, check: () => void): Promise<unknown> {
  const { field, callbacks, ruleValidators } = control;
  if (!field.id || !field.dynamic.includes(target)) return guobaFail("GUOBA_UNSUPPORTED");
  check();
  const context = guobaContext(field.id, values);
  const callback = callbacks[target];
  if (target === "validator") {
    if (callback) {
      try { if (!guobaPassed(await callback(input, context))) return false; }
      catch { return false; }
    }
    for (const rule of ruleValidators) {
      check();
      try { if (!guobaPassed(await rule(Object.freeze({ field: field.id }), input, context))) return false; }
      catch { return false; }
    }
    return true;
  }
  const result = await callback?.(context);
  if (target === "options") return guobaOptions(result);
  if (typeof result !== "boolean") return guobaFail("GUOBA_UNSUPPORTED");
  return result;
}

function guobaPassed(value: unknown) {
  return value === true || value === undefined || value instanceof GuobaResult && value.isOk;
}

function guobaIssue(field: GuobaField, value: GuobaValue, choices: GuobaOption[] | null) {
  const { component, constraints: { min, max, step, minLength, maxLength } } = field;
  if (component === "switch") return typeof value === "boolean" ? null : "type";
  if (component === "number" || component === "slider") {
    if (typeof value !== "number") return "type";
    if (min !== null && value < min || max !== null && value > max) return "range";
    if (step !== null) {
      const ticks = (value - (min ?? 0)) / step;
      if (!Number.isFinite(ticks) || Math.abs(ticks - Math.round(ticks)) > 1e-8) return "step";
    }
    return null;
  }
  if (component === "select" || component === "radio" || component === "multi-select") {
    if (component === "multi-select" && !Array.isArray(value)) return "type";
    const selected = component === "multi-select" ? value as GuobaValue[] : [value];
    return new Set(selected).size === selected.length && selected.every(entry => choices?.some(choice => !choice.disabled && choice.value === entry)) ? null : "option";
  }
  if (component === "array") return Array.isArray(value) ? null : "type";
  if (component === "object") return guobaObject(value) ? null : "type";
  if (typeof value !== "string") return "type";
  if (component === "color" && !/^#[0-9a-f]{6}(?:[0-9a-f]{2})?$/i.test(value)) return "format";
  if (component === "date") {
    if (!/^\d{4}-\d{2}-\d{2}$/.test(value)) return "format";
    const timestamp = Date.parse(`${value}T00:00:00.000Z`);
    if (!Number.isFinite(timestamp) || new Date(timestamp).toISOString().slice(0, 10) !== value) return "format";
  }
  const length = [...value].length;
  if (minLength !== null && length < minLength || maxLength !== null && length > maxLength) return "length";
  return null;
}

function guobaChanges(params: GuobaRecord): GuobaValues {
  const changes = guobaObject(guobaOwn(params, "changes"));
  if (!changes || Object.keys(changes).length > 64) return guobaFail("GUOBA_INVALID");
  return guobaJson(changes, 0, { nodes: 2048, bytes: 24576 }) as GuobaValues;
}

function guobaCandidate(data: GuobaData, changes: GuobaValues, form: GuobaForm): GuobaValues {
  const merged = { ...data.values };
  for (const { field } of form.fields) {
    const id = field.id;
    if (id !== null && !field.readOnly && !field.sensitive && !data.nestedSecrets.has(id) && Object.hasOwn(changes, id)) {
      const value = changes[id]!;
      if (!guobaSensitiveTree(value)) merged[id] = value;
    }
  }
  return merged;
}

async function guobaValidate(form: GuobaForm, data: GuobaData, changes: GuobaValues, allowSecrets: boolean, check: () => void): Promise<GuobaIssue[]> {
  const controls = new Map(form.fields.filter(control => control.field.id !== null).map(control => [control.field.id!, control]));
  const issues: GuobaIssue[] = [];
  const candidates = guobaCandidate(data, changes, form);
  const affected = new Set([...Object.keys(changes), ...form.fields.filter(control => control.field.id && !control.field.readOnly
    && control.field.dependsOn.some(id => Object.hasOwn(changes, id))).map(control => control.field.id!)]);
  for (const id of affected) {
    check();
    const control = controls.get(id);
    const edited = Object.hasOwn(changes, id);
    const value = edited ? changes[id] : data.raw[id];
    let error: string | null = null;
    if (!control) error = "unknown_field";
    else if (control.field.readOnly) error = "read_only";
    else if (data.nestedSecrets.has(id) || value !== undefined && guobaSensitiveTree(value)) error = "sensitive_structure";
    else if (edited && control.field.sensitive && (!allowSecrets || typeof value !== "string" || GUOBA_MASK.test(value))) error = "secret_authorization";
    else {
      const { field } = control;
      const visible = field.visible && (!field.dynamic.includes("visible") || await guobaDynamic(control, "visible", candidates, value, check) === true);
      if (!visible && edited) error = "hidden";
      if (visible) {
        const required = field.required || field.dynamic.includes("required") && await guobaDynamic(control, "required", candidates, value, check) === true;
        const empty = value === undefined || value === null || typeof value === "string" && !value.trim() || Array.isArray(value) && value.length === 0;
        if (required && empty) error = "required";
        if (!error && edited && value !== undefined) {
          const options = field.dynamic.includes("options") ? await guobaDynamic(control, "options", candidates, value, check) as GuobaOption[] : field.options;
          error = guobaIssue(field, value, options);
          if (!error && field.dynamic.includes("validator") && await guobaDynamic(control, "validator", candidates, value, check) !== true) error = "validator";
        }
      }
    }
    if (error) issues.push({ field: id, code: error });
  }
  return issues;
}

export class GuobaRuntime {
  private busy = false;
  private readonly key = guobaCrypto.randomBytes(32);
  private readonly modules = new Map<string, Promise<GuobaCallback>>();
  private readonly epochs = new Map<string, number>();

  constructor(private readonly frameworkRoot: string, private readonly grants: ReadonlyMap<string, GuobaGrant>) {}

  async run(method: GuobaMethod, pluginId: unknown, sha256: unknown, rawParams: unknown, current: () => boolean): Promise<GuobaOutcome> {
    const grant = guobaId(pluginId) ? this.grants.get(pluginId) : undefined;
    const fail = (code: GuobaCode): GuobaOutcome => ({ ok: false, error: { code } });
    if (typeof pluginId !== "string" || typeof sha256 !== "string" || !grant || grant.sha256 !== sha256) return fail("GUOBA_UNAUTHORIZED");
    if (this.busy) return fail("GUOBA_BUSY");
    this.busy = true;
    let timedOut = false;
    let writing = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const deadline = process.hrtime.bigint() + BigInt(GUOBA_TIME_MS) * 1_000_000n;
    const check = () => { if (!current() || timedOut || process.hrtime.bigint() > deadline) guobaFail(writing ? "GUOBA_SAVE_UNCERTAIN" : "GUOBA_TIMEOUT"); };
    const operation: Promise<GuobaOutcome> = this.execute(method, pluginId, grant, rawParams, check, () => { writing = true; })
      .then((result): GuobaOutcome => { check(); return Buffer.byteLength(JSON.stringify(result)) > GUOBA_RESPONSE_BYTES ? fail("GUOBA_LIMIT") : { ok: true, result }; })
      .catch((error: unknown) => fail(error instanceof GuobaFailure ? error.code : writing ? "GUOBA_SAVE_UNCERTAIN" : "GUOBA_FAILED"))
      .finally(() => { clearTimeout(timer); this.busy = false; });
    const timeout = new Promise<GuobaOutcome>(resolve => {
      timer = setTimeout(() => { timedOut = true; resolve(fail(writing ? "GUOBA_SAVE_UNCERTAIN" : "GUOBA_TIMEOUT")); }, GUOBA_TIME_MS);
      timer.unref();
    });
    return Promise.race([operation, timeout]);
  }

  private async execute(method: GuobaMethod, pluginId: string, grant: GuobaGrant, rawParams: unknown, check: () => void, beginWrite: () => void): Promise<GuobaRecord> {
    const params = guobaObject(rawParams);
    const keys = method === "schema" || method === "read" ? [] : method === "validate" ? ["changes"] : method === "save" ? ["changes", "revision", "allowSecrets"] : ["changes", "field", "target"];
    if (!guobaKeys(params, keys)) return guobaFail("GUOBA_INVALID");
    const changes = method === "schema" || method === "read" ? {} : guobaChanges(params);
    const revision = guobaOwn(params, "revision");
    const allowSecrets = guobaOwn(params, "allowSecrets");
    const targetId = guobaOwn(params, "field");
    const target = guobaOwn(params, "target");
    if (method === "save" && (typeof revision !== "string" || !GUOBA_SHA.test(revision) || typeof allowSecrets !== "boolean" || !Object.keys(changes).length)
      || method === "resolve" && (!guobaField(targetId) || !guobaTarget(target))) return guobaFail("GUOBA_INVALID");
    if (allowSecrets === true && !grant.allowSecrets) return guobaFail("GUOBA_UNAUTHORIZED");
    check();
    const verified = guobaVerified(this.frameworkRoot, pluginId, grant.sha256);
    check();
    let support = this.modules.get(pluginId);
    if (!support) {
      support = guobaImport(verified);
      this.modules.set(pluginId, support);
    }
    const form = await guobaForm(await support, check);
    if (method === "schema") return { version: 1,
      plugin: { id: pluginId, title: guobaText(guobaOwn(form.info, "title"), 240) ?? pluginId, description: guobaText(guobaOwn(form.info, "description"), 1024), link: guobaLink(guobaOwn(form.info, "link")) },
      fields: form.fields.map(({ field }) => field), writable: !!form.save && form.fields.some(({ field }) => field.id !== null && !field.readOnly),
    };
    const epoch = this.epochs.get(pluginId) ?? 0;
    const initial = await guobaRead(form, this.key, pluginId, grant.sha256, epoch, check);
    if (method === "read") return { values: initial.values, masked: initial.masked, revision: initial.revision };
    if (method === "resolve" && guobaField(targetId) && guobaTarget(target)) {
      const control = form.fields.find(({ field }) => field.id === targetId);
      const declared = new Map(form.fields.map(({ field }) => [field.id, field]));
      if (!control || control.field.sensitive || initial.nestedSecrets.has(targetId)) return guobaFail("GUOBA_UNSUPPORTED");
      for (const [id, value] of Object.entries(changes)) {
        const field = declared.get(id);
        if (!field || field.sensitive || field.readOnly || guobaSensitiveTree(value) || initial.nestedSecrets.has(id)) return guobaFail("GUOBA_INVALID");
      }
      const candidates = guobaCandidate(initial, changes, form);
      return { field: targetId, target, value: await guobaDynamic(control, target, candidates, candidates[targetId], check) };
    }
    if (method === "save" && initial.revision !== revision) return guobaFail("GUOBA_CONFLICT");
    const issues = await guobaValidate(form, initial, changes, allowSecrets === true && grant.allowSecrets, check);
    if (method === "validate") return { valid: !issues.length, issues };
    if (issues.length) return guobaFail("GUOBA_INVALID");
    if (!form.save) return guobaFail("GUOBA_UNSUPPORTED");
    const latest = await guobaRead(form, this.key, pluginId, grant.sha256, epoch, check);
    if (latest.revision !== revision) return guobaFail("GUOBA_CONFLICT");
    check();
    guobaVerified(this.frameworkRoot, pluginId, grant.sha256);
    check();
    this.epochs.set(pluginId, epoch + 1);
    beginWrite();
    const result = await form.save.call(form.config, changes, Object.freeze({ Result: GuobaResult }));
    if (result === false || result instanceof GuobaResult && !result.isOk) return guobaFail("GUOBA_FAILED");
    if (result !== true && !(result instanceof GuobaResult)) return guobaFail("GUOBA_SAVE_UNCERTAIN");
    return { status: "saved", restart: "unknown" };
  }
}
