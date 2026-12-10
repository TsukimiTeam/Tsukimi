import * as guobaCrypto from "node:crypto";
import * as guobaFs from "node:fs";
import { registerHooks as guobaRegisterHooks } from "node:module";
import * as guobaPath from "node:path";
import { pathToFileURL as guobaFileUrl } from "node:url";
const GUOBA_FIELDS = 128;
const GUOBA_RESPONSE_BYTES = 58 * 1024;
const GUOBA_SOURCE_BYTES = 256 * 1024;
const GUOBA_TIME_MS = 3500;
const GUOBA_SHA = /^[a-f0-9]{64}$/;
const GUOBA_BLOCKED_KEYS = new Set(["__proto__", "constructor", "prototype"]);
const GUOBA_SECRET_WORD = /pass(?:word|phrase|wd)?|(?:^|[._-])pwd|secret|token|credential|private[_-]?key|api[_-]?key|cookie|authorization|jwt/i;
const GUOBA_MASK = /^(?:[*•●]{3,}|\[?(?:redacted|masked)\]?)$/i;
class GuobaFailure extends Error {
    code;
    constructor(code) {
        super(code);
        this.code = code;
    }
}
function guobaFail(code) { throw new GuobaFailure(code); }
function guobaObject(value) {
    if (value === null || typeof value !== "object" || Array.isArray(value))
        return;
    const prototype = Object.getPrototypeOf(value);
    if (prototype === Object.prototype || prototype === null)
        return value;
}
function guobaOwn(value, key) {
    return value ? Object.getOwnPropertyDescriptor(value, key)?.value : undefined;
}
function guobaCallback(value) {
    return typeof value === "function" ? value : undefined;
}
function guobaKeys(value, keys) {
    return !!value && Object.keys(value).length === keys.length && keys.every(key => Object.hasOwn(value, key));
}
function guobaId(value) {
    return typeof value === "string" && /^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/.test(value) && !value.endsWith(".")
        && !/^(?:con|prn|aux|nul|com[0-9]|lpt[0-9])(?:\.|$)/i.test(value);
}
function guobaField(value) {
    return typeof value === "string" && value.length <= 128 && /^[A-Za-z0-9_-]+(?:\.[A-Za-z0-9_-]+)*$/.test(value)
        && value.split(".").length <= 8 && value.split(".").every(key => !GUOBA_BLOCKED_KEYS.has(key));
}
function guobaMethod(value) {
    return value === "schema" || value === "read" || value === "validate" || value === "save" || value === "resolve";
}
function guobaTarget(value) {
    return value === "options" || value === "visible" || value === "required" || value === "validator";
}
function guobaGrants(raw) {
    const grants = new Map();
    if (!raw || Buffer.byteLength(raw) > 4096)
        return grants;
    try {
        const parsed = JSON.parse(raw);
        if (!Array.isArray(parsed) || parsed.length > 16)
            return grants;
        const seen = new Set();
        for (const item of parsed) {
            const value = guobaObject(item);
            if (!guobaKeys(value, ["pluginId", "sha256", "allowSecrets"]))
                return new Map();
            const { pluginId, sha256, allowSecrets } = value;
            if (!guobaId(pluginId) || seen.has(pluginId.toLowerCase()) || typeof sha256 !== "string" || !GUOBA_SHA.test(sha256)
                || typeof allowSecrets !== "boolean")
                return new Map();
            seen.add(pluginId.toLowerCase());
            grants.set(pluginId, { sha256, allowSecrets });
        }
    }
    catch {
        return new Map();
    }
    return grants;
}
function guobaPathEqual(left, right) {
    return process.platform === "win32" ? left.toLowerCase() === right.toLowerCase() : left === right;
}
function guobaIdentity(left, right) {
    return left.ino === right.ino && left.dev === right.dev && left.ino !== 0n;
}
function guobaVerified(frameworkRoot, pluginId, digest) {
    try {
        const root = guobaPath.resolve(frameworkRoot);
        const pluginFolder = guobaPath.join(root, "plugins", pluginId);
        const folders = [root, guobaPath.dirname(pluginFolder), pluginFolder];
        const statPath = (name) => guobaFs.lstatSync(name, { bigint: true });
        const isCanonical = (name) => guobaPathEqual(guobaFs.realpathSync.native(name), name);
        if (!guobaPathEqual(guobaFs.realpathSync.native(process.cwd()), root))
            guobaFail("GUOBA_SOURCE_CHANGED");
        const identities = folders.map(folder => {
            const stat = statPath(folder);
            if (!stat.isDirectory() || !isCanonical(folder))
                guobaFail("GUOBA_SOURCE_CHANGED");
            return { folder, stat };
        });
        const index = guobaPath.join(pluginFolder, "index.js");
        const git = guobaPath.join(pluginFolder, ".git");
        const indexStat = guobaFs.lstatSync(index, { throwIfNoEntry: false });
        const gitStat = guobaFs.lstatSync(git, { throwIfNoEntry: false });
        if (!(indexStat?.isFile() && isCanonical(index)) && !(gitStat?.isDirectory() && isCanonical(git)))
            guobaFail("GUOBA_UNSUPPORTED");
        const entry = guobaPath.join(pluginFolder, "guoba.support.js");
        const entryStat = statPath(entry);
        if (!entryStat.isFile() || entryStat.nlink !== 1n || !isCanonical(entry))
            guobaFail("GUOBA_SOURCE_CHANGED");
        const descriptor = guobaFs.openSync(entry, guobaFs.constants.O_RDONLY | (guobaFs.constants.O_NOFOLLOW ?? 0) | (guobaFs.constants.O_NONBLOCK ?? 0));
        try {
            const stat = guobaFs.fstatSync(descriptor, { bigint: true });
            if (!stat.isFile() || stat.nlink !== 1n || !guobaIdentity(stat, entryStat))
                guobaFail("GUOBA_SOURCE_CHANGED");
            if (stat.size <= 0n || stat.size > BigInt(GUOBA_SOURCE_BYTES))
                guobaFail("GUOBA_LIMIT");
            const bytes = Buffer.alloc(Number(stat.size));
            let offset = 0;
            while (offset < bytes.length) {
                const count = guobaFs.readSync(descriptor, bytes, offset, bytes.length - offset, offset);
                if (!count)
                    guobaFail("GUOBA_SOURCE_CHANGED");
                offset += count;
            }
            const after = guobaFs.fstatSync(descriptor, { bigint: true });
            if (after.size !== stat.size || after.mtimeNs !== stat.mtimeNs || after.ctimeNs !== stat.ctimeNs || after.nlink !== 1n
                || !guobaIdentity(statPath(entry), stat) || !isCanonical(entry)
                || identities.some(({ folder, stat }) => !guobaIdentity(statPath(folder), stat) || !isCanonical(folder))
                || guobaCrypto.createHash("sha256").update(bytes).digest("hex") !== digest)
                guobaFail("GUOBA_SOURCE_CHANGED");
            return { entry, bytes };
        }
        finally {
            guobaFs.closeSync(descriptor);
        }
    }
    catch (error) {
        if (error instanceof GuobaFailure)
            throw error;
        return guobaFail("GUOBA_SOURCE_CHANGED");
    }
}
async function guobaImport(verified) {
    const url = guobaFileUrl(verified.entry);
    url.searchParams.set("tsukimiGuoba", guobaCrypto.randomBytes(16).toString("hex"));
    let loaded = false;
    const hook = guobaRegisterHooks({
        resolve(specifier, context, next) {
            if (specifier === url.href)
                return { url: url.href, format: "module", shortCircuit: true };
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
        const module = await import(url.href);
        const callback = guobaCallback(guobaOwn(module, "supportGuoba"));
        if (!loaded || !callback)
            guobaFail("GUOBA_UNSUPPORTED");
        return callback;
    }
    finally {
        hook.deregister();
    }
}
function guobaText(value, maximum) {
    if (typeof value !== "string" || !value || Buffer.byteLength(value) > maximum || /[<>\p{Cc}\p{Cf}]/u.test(value.replace(/[\t\n\r]/g, "")))
        return null;
    return value;
}
function guobaLink(value) {
    if (typeof value !== "string" || !/^https:\/\/[^\s]+$/.test(value) || Buffer.byteLength(value) > 512)
        return null;
    try {
        const url = new URL(value);
        return url.protocol === "https:" && !url.username && !url.password && !/[@?#\s]/.test(url.href.slice(8)) && Buffer.byteLength(url.href) <= 512 ? url.href : null;
    }
    catch {
        return null;
    }
}
function guobaJson(value, depth = 0, budget = { nodes: 512, bytes: 16384 }) {
    if (--budget.nodes < 0 || depth > 6)
        return guobaFail("GUOBA_LIMIT");
    if (value === null || typeof value === "boolean")
        return value;
    if (typeof value === "number" && Number.isFinite(value))
        return value;
    if (typeof value === "string") {
        if (Buffer.byteLength(value) > 4096 || (budget.bytes -= Buffer.byteLength(value)) < 0)
            return guobaFail("GUOBA_LIMIT");
        return value;
    }
    if (Array.isArray(value)) {
        if (value.length > 128)
            return guobaFail("GUOBA_LIMIT");
        return Array.from({ length: value.length }, (_, index) => guobaJson(guobaOwn(value, String(index)), depth + 1, budget));
    }
    const object = guobaObject(value);
    if (!object)
        return guobaFail("GUOBA_INVALID");
    const keys = Object.keys(object).sort();
    if (keys.length > 128)
        return guobaFail("GUOBA_LIMIT");
    return Object.fromEntries(keys.map(key => {
        if (!guobaField(key) || (budget.bytes -= Buffer.byteLength(key)) < 0)
            return guobaFail("GUOBA_INVALID");
        return [key, guobaJson(guobaOwn(object, key), depth + 1, budget)];
    }));
}
function guobaSensitiveTree(value) {
    if (typeof value === "string" && /^[a-z][a-z0-9+.-]*:\/\//i.test(value)) {
        try {
            const url = new URL(value);
            return !!(url.username || url.password || [...url.searchParams.keys()].some(key => GUOBA_SECRET_WORD.test(key)));
        }
        catch {
            return false;
        }
    }
    if (!value || typeof value !== "object")
        return false;
    if (Array.isArray(value))
        return value.some(guobaSensitiveTree);
    return Object.entries(value).some(([key, child]) => GUOBA_SECRET_WORD.test(key) || guobaSensitiveTree(child));
}
function guobaNumber(value) {
    return typeof value === "number" && Number.isFinite(value) ? value : null;
}
function guobaBound(value) {
    return typeof value === "number" && Number.isSafeInteger(value) && value >= 0 && value <= 4096 ? value : null;
}
function guobaOptions(value) {
    if (!Array.isArray(value) || value.length > 64)
        return guobaFail("GUOBA_UNSUPPORTED");
    const seen = new Set();
    return Array.from({ length: value.length }, (_, index) => {
        const item = guobaObject(guobaOwn(value, String(index)));
        const option = guobaOwn(item, "value");
        const label = guobaText(guobaOwn(item, "label"), 240);
        if (!label || !(typeof option === "boolean" || guobaNumber(option) !== null || guobaText(option, 240)))
            return guobaFail("GUOBA_UNSUPPORTED");
        const scalar = option;
        if (seen.has(scalar))
            return guobaFail("GUOBA_UNSUPPORTED");
        seen.add(scalar);
        return { label, value: scalar, disabled: guobaOwn(item, "disabled") === true };
    });
}
const GUOBA_COMPONENTS = {
    Input: "input", InputTextArea: "textarea", Textarea: "textarea", InputNumber: "number", InputPassword: "password",
    Switch: "switch", Checkbox: "switch", Select: "select", CheckboxGroup: "multi-select", RadioGroup: "radio", RadioButtonGroup: "radio",
    Array: "array", Object: "object", ColorPicker: "color", Slider: "slider", DatePicker: "date", Divider: "group", SOFT_GROUP_BEGIN: "group",
};
function guobaControl(raw) {
    const schema = guobaObject(raw);
    if (!schema)
        return guobaFail("GUOBA_UNSUPPORTED");
    const original = guobaOwn(schema, "component");
    const id = guobaOwn(schema, "field");
    const props = guobaObject(guobaOwn(schema, "componentProps"));
    const validators = [];
    const callbacks = {};
    const options = guobaOwn(props, "options") ?? guobaOwn(schema, "options");
    const visible = [guobaOwn(schema, "show"), guobaOwn(schema, "ifShow"), guobaOwn(schema, "visible")].filter(value => value !== undefined);
    const required = guobaOwn(schema, "required");
    let component = typeof original === "string" && Object.hasOwn(GUOBA_COMPONENTS, original) ? GUOBA_COMPONENTS[original] : "unsupported";
    if (component === "select" && guobaOwn(props, "mode") === "multiple")
        component = "multi-select";
    if ((component === "group" && id !== undefined) || (component !== "group" && !guobaField(id)))
        return guobaFail("GUOBA_UNSUPPORTED");
    const sensitive = component === "password" || guobaOwn(schema, "sensitive") === true || typeof id === "string" && GUOBA_SECRET_WORD.test(id);
    const clientOnly = ["render", "slot", "renderComponentContent", "dynamicDisabled", "dynamicRules", "valueField"].some(key => guobaOwn(schema, key) !== undefined)
        || guobaCallback(guobaOwn(schema, "componentProps")) || guobaOwn(props, "api") !== undefined || guobaOwn(props, "onChange") !== undefined
        || (component === "select" && guobaOwn(props, "mode") !== undefined)
        || (component === "date" && guobaOwn(props, "valueFormat") !== undefined && guobaOwn(props, "valueFormat") !== "YYYY-MM-DD");
    let unsupportedReason = component === "unsupported" ? "custom_component" : clientOnly ? "client_only_behavior" : null;
    const optionFunction = guobaCallback(options);
    if (optionFunction)
        callbacks.options = optionFunction;
    if (visible.some(value => typeof value === "function"))
        callbacks.visible = async (context) => {
            for (const check of visible) {
                const callback = guobaCallback(check);
                const result = callback ? await callback(context) : check;
                if (typeof result !== "boolean")
                    return guobaFail("GUOBA_UNSUPPORTED");
                if (!result)
                    return false;
            }
            return true;
        };
    const requiredFunction = guobaCallback(required);
    if (requiredFunction)
        callbacks.required = requiredFunction;
    const validator = guobaCallback(guobaOwn(schema, "validator"));
    if (validator)
        callbacks.validator = validator;
    if (visible.some(value => typeof value !== "boolean" && typeof value !== "function") || required !== undefined && typeof required !== "boolean" && !requiredFunction
        || guobaOwn(schema, "validator") !== undefined && !validator)
        unsupportedReason ??= "client_only_behavior";
    const rules = guobaOwn(schema, "rules");
    let ruleRequired = false;
    if (rules !== undefined) {
        if (!Array.isArray(rules) || rules.length > 8)
            unsupportedReason ??= "unsupported_rule";
        else
            for (const value of rules) {
                const rule = guobaObject(value);
                if (!rule || Object.keys(rule).some(key => !["required", "validator", "message", "trigger"].includes(key))) {
                    unsupportedReason ??= "unsupported_rule";
                    continue;
                }
                if (guobaOwn(rule, "required") === true)
                    ruleRequired = true;
                const callback = guobaCallback(guobaOwn(rule, "validator"));
                if (callback)
                    validators.push(callback);
                else if (guobaOwn(rule, "validator") !== undefined)
                    unsupportedReason ??= "unsupported_rule";
            }
    }
    const rawDependencies = guobaOwn(schema, "dependsOn");
    let dependsOn = [];
    if (rawDependencies !== undefined) {
        if (Array.isArray(rawDependencies) && rawDependencies.length <= 16 && rawDependencies.every(guobaField))
            dependsOn = [...new Set(rawDependencies)];
        else
            unsupportedReason ??= "unsupported_dependency";
    }
    const choice = component === "select" || component === "multi-select" || component === "radio";
    let safeOptions = null;
    if (choice && sensitive)
        unsupportedReason ??= "sensitive_choice";
    else if (choice && !optionFunction) {
        try {
            safeOptions = guobaOptions(options);
        }
        catch {
            unsupportedReason ??= "unsupported_options";
        }
    }
    const constraints = {
        min: guobaNumber(guobaOwn(props, "min")), max: guobaNumber(guobaOwn(props, "max")),
        step: guobaNumber(guobaOwn(props, "step")), minLength: guobaBound(guobaOwn(props, "minLength")), maxLength: guobaBound(guobaOwn(props, "maxLength")),
    };
    if (constraints.min !== null && constraints.max !== null && constraints.min > constraints.max || constraints.step !== null && constraints.step <= 0
        || constraints.minLength !== null && constraints.maxLength !== null && constraints.minLength > constraints.maxLength)
        unsupportedReason ??= "unsupported_constraints";
    let defaultValue = null;
    if (!sensitive && !unsupportedReason && guobaOwn(schema, "defaultValue") !== undefined) {
        try {
            const value = guobaJson(guobaOwn(schema, "defaultValue"));
            if (!guobaSensitiveTree(value))
                defaultValue = value;
        }
        catch {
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
            dynamic: unsupportedReason ? [] : ["options", "visible", "required", "validator"].filter(target => callbacks[target] || target === "validator" && validators.length),
            dependsOn, constraints, unsupportedReason,
        } };
}
class GuobaResult {
    code;
    result;
    message;
    constructor(code, result, message) {
        this.code = code;
        this.result = result;
        this.message = message;
    }
    get isOk() { return this.code === 0; }
    static ok(result, message) { return new GuobaResult(0, result, message); }
    static error(reason, detail) {
        const code = typeof reason === "number" && Number.isSafeInteger(reason) && reason !== 0 ? reason : -1;
        return new GuobaResult(code, detail, typeof reason === "string" ? reason : undefined);
    }
}
async function guobaForm(support, check) {
    check();
    const response = guobaObject(await support());
    const config = guobaObject(guobaOwn(response, "configInfo"));
    const info = guobaObject(guobaOwn(response, "pluginInfo")) ?? {};
    const read = guobaCallback(guobaOwn(config, "getConfigData"));
    const save = guobaCallback(guobaOwn(config, "setConfigData"));
    if (!config || !read)
        return guobaFail("GUOBA_UNSUPPORTED");
    const schemaSource = guobaOwn(config, "schemas");
    const schemaFunction = guobaCallback(schemaSource);
    check();
    const raw = schemaFunction ? await schemaFunction.call(config) : await schemaSource;
    if (!Array.isArray(raw) || raw.length > GUOBA_FIELDS)
        return guobaFail("GUOBA_UNSUPPORTED");
    const fields = raw.map(guobaControl);
    const ids = new Set();
    for (const { field } of fields) {
        if (field.id !== null) {
            const id = field.id;
            if ([...ids].some(existing => existing === id || existing.startsWith(`${id}.`) || id.startsWith(`${existing}.`)))
                return guobaFail("GUOBA_UNSUPPORTED");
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
function guobaReadField(object, id) {
    if (Object.hasOwn(object, id))
        return guobaOwn(object, id);
    let current = object;
    for (const segment of id.split("."))
        current = guobaOwn(guobaObject(current), segment);
    return current;
}
async function guobaRead(form, key, pluginId, sha256, epoch, check) {
    check();
    const read = guobaObject(await form.read.call(form.config));
    if (!read)
        return guobaFail("GUOBA_UNSUPPORTED");
    const raw = {};
    const values = {};
    const masked = [];
    const nestedSecrets = new Set();
    for (const { field } of form.fields) {
        const id = field.id;
        if (id === null || field.unsupportedReason)
            continue;
        const input = guobaReadField(read, id);
        if (input === undefined)
            continue;
        const value = guobaJson(input);
        raw[id] = value;
        if (guobaSensitiveTree(value))
            nestedSecrets.add(id);
        if (field.sensitive || nestedSecrets.has(id))
            masked.push(id);
        else
            values[id] = value;
    }
    const projection = Object.fromEntries(Object.entries(raw).sort(([left], [right]) => left < right ? -1 : left > right ? 1 : 0));
    const revision = guobaCrypto.createHmac("sha256", key).update(JSON.stringify([pluginId, sha256, epoch, form.fields.map(control => control.field), projection])).digest("hex");
    return { raw, values, masked, nestedSecrets, revision };
}
function guobaContext(id, values) {
    const snapshot = Object.freeze(guobaJson(values, 0, { nodes: 2048, bytes: 40960 }));
    return Object.freeze({ field: id, values: snapshot, model: snapshot, formModel: snapshot, Result: GuobaResult });
}
async function guobaDynamic(control, target, values, input, check) {
    const { field, callbacks, ruleValidators } = control;
    if (!field.id || !field.dynamic.includes(target))
        return guobaFail("GUOBA_UNSUPPORTED");
    check();
    const context = guobaContext(field.id, values);
    const callback = callbacks[target];
    if (target === "validator") {
        if (callback) {
            try {
                if (!guobaPassed(await callback(input, context)))
                    return false;
            }
            catch {
                return false;
            }
        }
        for (const rule of ruleValidators) {
            check();
            try {
                if (!guobaPassed(await rule(Object.freeze({ field: field.id }), input, context)))
                    return false;
            }
            catch {
                return false;
            }
        }
        return true;
    }
    const result = await callback?.(context);
    if (target === "options")
        return guobaOptions(result);
    if (typeof result !== "boolean")
        return guobaFail("GUOBA_UNSUPPORTED");
    return result;
}
function guobaPassed(value) {
    return value === true || value === undefined || value instanceof GuobaResult && value.isOk;
}
function guobaIssue(field, value, choices) {
    const { component, constraints: { min, max, step, minLength, maxLength } } = field;
    if (component === "switch")
        return typeof value === "boolean" ? null : "type";
    if (component === "number" || component === "slider") {
        if (typeof value !== "number")
            return "type";
        if (min !== null && value < min || max !== null && value > max)
            return "range";
        if (step !== null) {
            const ticks = (value - (min ?? 0)) / step;
            if (!Number.isFinite(ticks) || Math.abs(ticks - Math.round(ticks)) > 1e-8)
                return "step";
        }
        return null;
    }
    if (component === "select" || component === "radio" || component === "multi-select") {
        if (component === "multi-select" && !Array.isArray(value))
            return "type";
        const selected = component === "multi-select" ? value : [value];
        return new Set(selected).size === selected.length && selected.every(entry => choices?.some(choice => !choice.disabled && choice.value === entry)) ? null : "option";
    }
    if (component === "array")
        return Array.isArray(value) ? null : "type";
    if (component === "object")
        return guobaObject(value) ? null : "type";
    if (typeof value !== "string")
        return "type";
    if (component === "color" && !/^#[0-9a-f]{6}(?:[0-9a-f]{2})?$/i.test(value))
        return "format";
    if (component === "date") {
        if (!/^\d{4}-\d{2}-\d{2}$/.test(value))
            return "format";
        const timestamp = Date.parse(`${value}T00:00:00.000Z`);
        if (!Number.isFinite(timestamp) || new Date(timestamp).toISOString().slice(0, 10) !== value)
            return "format";
    }
    const length = [...value].length;
    if (minLength !== null && length < minLength || maxLength !== null && length > maxLength)
        return "length";
    return null;
}
function guobaChanges(params) {
    const changes = guobaObject(guobaOwn(params, "changes"));
    if (!changes || Object.keys(changes).length > 64)
        return guobaFail("GUOBA_INVALID");
    return guobaJson(changes, 0, { nodes: 2048, bytes: 24576 });
}
function guobaCandidate(data, changes, form) {
    const merged = { ...data.values };
    for (const { field } of form.fields) {
        const id = field.id;
        if (id !== null && !field.readOnly && !field.sensitive && !data.nestedSecrets.has(id) && Object.hasOwn(changes, id)) {
            const value = changes[id];
            if (!guobaSensitiveTree(value))
                merged[id] = value;
        }
    }
    return merged;
}
async function guobaValidate(form, data, changes, allowSecrets, check) {
    const controls = new Map(form.fields.filter(control => control.field.id !== null).map(control => [control.field.id, control]));
    const issues = [];
    const candidates = guobaCandidate(data, changes, form);
    const affected = new Set([...Object.keys(changes), ...form.fields.filter(control => control.field.id && !control.field.readOnly
            && control.field.dependsOn.some(id => Object.hasOwn(changes, id))).map(control => control.field.id)]);
    for (const id of affected) {
        check();
        const control = controls.get(id);
        const edited = Object.hasOwn(changes, id);
        const value = edited ? changes[id] : data.raw[id];
        let error = null;
        if (!control)
            error = "unknown_field";
        else if (control.field.readOnly)
            error = "read_only";
        else if (data.nestedSecrets.has(id) || value !== undefined && guobaSensitiveTree(value))
            error = "sensitive_structure";
        else if (edited && control.field.sensitive && (!allowSecrets || typeof value !== "string" || GUOBA_MASK.test(value)))
            error = "secret_authorization";
        else {
            const { field } = control;
            const visible = field.visible && (!field.dynamic.includes("visible") || await guobaDynamic(control, "visible", candidates, value, check) === true);
            if (!visible && edited)
                error = "hidden";
            if (visible) {
                const required = field.required || field.dynamic.includes("required") && await guobaDynamic(control, "required", candidates, value, check) === true;
                const empty = value === undefined || value === null || typeof value === "string" && !value.trim() || Array.isArray(value) && value.length === 0;
                if (required && empty)
                    error = "required";
                if (!error && edited && value !== undefined) {
                    const options = field.dynamic.includes("options") ? await guobaDynamic(control, "options", candidates, value, check) : field.options;
                    error = guobaIssue(field, value, options);
                    if (!error && field.dynamic.includes("validator") && await guobaDynamic(control, "validator", candidates, value, check) !== true)
                        error = "validator";
                }
            }
        }
        if (error)
            issues.push({ field: id, code: error });
    }
    return issues;
}
class GuobaRuntime {
    frameworkRoot;
    grants;
    busy = false;
    key = guobaCrypto.randomBytes(32);
    modules = new Map();
    epochs = new Map();
    constructor(frameworkRoot, grants) {
        this.frameworkRoot = frameworkRoot;
        this.grants = grants;
    }
    async run(method, pluginId, sha256, rawParams, current) {
        const grant = guobaId(pluginId) ? this.grants.get(pluginId) : undefined;
        const fail = (code) => ({ ok: false, error: { code } });
        if (typeof pluginId !== "string" || typeof sha256 !== "string" || !grant || grant.sha256 !== sha256)
            return fail("GUOBA_UNAUTHORIZED");
        if (this.busy)
            return fail("GUOBA_BUSY");
        this.busy = true;
        let timedOut = false;
        let writing = false;
        let timer;
        const deadline = process.hrtime.bigint() + BigInt(GUOBA_TIME_MS) * 1000000n;
        const check = () => { if (!current() || timedOut || process.hrtime.bigint() > deadline)
            guobaFail(writing ? "GUOBA_SAVE_UNCERTAIN" : "GUOBA_TIMEOUT"); };
        const operation = this.execute(method, pluginId, grant, rawParams, check, () => { writing = true; })
            .then((result) => { check(); return Buffer.byteLength(JSON.stringify(result)) > GUOBA_RESPONSE_BYTES ? fail("GUOBA_LIMIT") : { ok: true, result }; })
            .catch((error) => fail(error instanceof GuobaFailure ? error.code : writing ? "GUOBA_SAVE_UNCERTAIN" : "GUOBA_FAILED"))
            .finally(() => { clearTimeout(timer); this.busy = false; });
        const timeout = new Promise(resolve => {
            timer = setTimeout(() => { timedOut = true; resolve(fail(writing ? "GUOBA_SAVE_UNCERTAIN" : "GUOBA_TIMEOUT")); }, GUOBA_TIME_MS);
            timer.unref();
        });
        return Promise.race([operation, timeout]);
    }
    async execute(method, pluginId, grant, rawParams, check, beginWrite) {
        const params = guobaObject(rawParams);
        const keys = method === "schema" || method === "read" ? [] : method === "validate" ? ["changes"] : method === "save" ? ["changes", "revision", "allowSecrets"] : ["changes", "field", "target"];
        if (!guobaKeys(params, keys))
            return guobaFail("GUOBA_INVALID");
        const changes = method === "schema" || method === "read" ? {} : guobaChanges(params);
        const revision = guobaOwn(params, "revision");
        const allowSecrets = guobaOwn(params, "allowSecrets");
        const targetId = guobaOwn(params, "field");
        const target = guobaOwn(params, "target");
        if (method === "save" && (typeof revision !== "string" || !GUOBA_SHA.test(revision) || typeof allowSecrets !== "boolean" || !Object.keys(changes).length)
            || method === "resolve" && (!guobaField(targetId) || !guobaTarget(target)))
            return guobaFail("GUOBA_INVALID");
        if (allowSecrets === true && !grant.allowSecrets)
            return guobaFail("GUOBA_UNAUTHORIZED");
        check();
        const verified = guobaVerified(this.frameworkRoot, pluginId, grant.sha256);
        check();
        let support = this.modules.get(pluginId);
        if (!support) {
            support = guobaImport(verified);
            this.modules.set(pluginId, support);
        }
        const form = await guobaForm(await support, check);
        if (method === "schema")
            return { version: 1,
                plugin: { id: pluginId, title: guobaText(guobaOwn(form.info, "title"), 240) ?? pluginId, description: guobaText(guobaOwn(form.info, "description"), 1024), link: guobaLink(guobaOwn(form.info, "link")) },
                fields: form.fields.map(({ field }) => field), writable: !!form.save && form.fields.some(({ field }) => field.id !== null && !field.readOnly),
            };
        const epoch = this.epochs.get(pluginId) ?? 0;
        const initial = await guobaRead(form, this.key, pluginId, grant.sha256, epoch, check);
        if (method === "read")
            return { values: initial.values, masked: initial.masked, revision: initial.revision };
        if (method === "resolve" && guobaField(targetId) && guobaTarget(target)) {
            const control = form.fields.find(({ field }) => field.id === targetId);
            const declared = new Map(form.fields.map(({ field }) => [field.id, field]));
            if (!control || control.field.sensitive || initial.nestedSecrets.has(targetId))
                return guobaFail("GUOBA_UNSUPPORTED");
            for (const [id, value] of Object.entries(changes)) {
                const field = declared.get(id);
                if (!field || field.sensitive || field.readOnly || guobaSensitiveTree(value) || initial.nestedSecrets.has(id))
                    return guobaFail("GUOBA_INVALID");
            }
            const candidates = guobaCandidate(initial, changes, form);
            return { field: targetId, target, value: await guobaDynamic(control, target, candidates, candidates[targetId], check) };
        }
        if (method === "save" && initial.revision !== revision)
            return guobaFail("GUOBA_CONFLICT");
        const issues = await guobaValidate(form, initial, changes, allowSecrets === true && grant.allowSecrets, check);
        if (method === "validate")
            return { valid: !issues.length, issues };
        if (issues.length)
            return guobaFail("GUOBA_INVALID");
        if (!form.save)
            return guobaFail("GUOBA_UNSUPPORTED");
        const latest = await guobaRead(form, this.key, pluginId, grant.sha256, epoch, check);
        if (latest.revision !== revision)
            return guobaFail("GUOBA_CONFLICT");
        check();
        guobaVerified(this.frameworkRoot, pluginId, grant.sha256);
        check();
        this.epochs.set(pluginId, epoch + 1);
        beginWrite();
        const result = await form.save.call(form.config, changes, Object.freeze({ Result: GuobaResult }));
        if (result === false || result instanceof GuobaResult && !result.isOk)
            return guobaFail("GUOBA_FAILED");
        if (result !== true && !(result instanceof GuobaResult))
            return guobaFail("GUOBA_SAVE_UNCERTAIN");
        return { status: "saved", restart: "unknown" };
    }
}

import { createHmac, randomBytes, timingSafeEqual } from "node:crypto";
import { monitorEventLoopDelay } from "node:perf_hooks";
import { isAbsolute, join } from "node:path";
import { pathToFileURL } from "node:url";
const host = globalThis;
const MAX_FRAME_BYTES = 65536;
function record(value) {
    return value !== null && typeof value === "object" ? value : undefined;
}
function publicText(value, maximum) {
    if (typeof value !== "string" || value.length === 0 || Buffer.byteLength(value) > maximum || /[\p{Cc}\p{Cf}]/u.test(value))
        return;
    return value;
}
function identifier(value) {
    const text = typeof value === "number" && Number.isSafeInteger(value) ? String(value) : publicText(value, 96);
    return text && /^[a-zA-Z0-9._-]+$/.test(text) ? text : undefined;
}
function accountStatus(client) {
    if (typeof client?.isOnline !== "function")
        return "unknown";
    try {
        const online = client.isOnline.call(client);
        return online === true ? "online" : online === false ? "offline" : "unknown";
    }
    catch {
        return "unknown";
    }
}
function account(adapterId, platform, accountId, state, nickname, avatar) {
    const value = { adapter: `${platform}:${adapterId}`, accountId, state, nickname: null, avatarUrl: null, onlineSince: null };
    const safeName = publicText(nickname, 96);
    if (safeName)
        value.nickname = safeName;
    const raw = publicText(avatar, 512);
    if (raw) {
        try {
            const url = new URL(raw);
            if (url.protocol === "https:" && !url.username && !url.password && !url.search && !url.hash)
                value.avatarUrl = url.href;
        }
        catch {
            return value;
        }
    }
    return value;
}
function trssAccounts(bot) {
    const accounts = [];
    const bots = record(bot.bots);
    if (!bots)
        return accounts;
    for (const key of Object.keys(bots).slice(0, 512)) {
        const item = record(bots[key]);
        const adapter = record(item?.adapter);
        if (!item || !adapter)
            continue;
        try {
            if (adapter.name === "OneBotv11" && adapter.id === "QQ") {
                if (!/^[1-9][0-9]{0,15}$/.test(key))
                    continue;
                const socket = record(item.ws);
                const info = record(item.info);
                const state = socket?.readyState === 1 && String(info?.user_id) === key ? "online" : socket?.readyState === 0 ? "connecting" : "unknown";
                accounts.push(account("onebot_v11", "qq", key, state, info?.nickname, undefined));
            }
            else if (adapter.name === "ICQQ" && adapter.id === "QQ") {
                if (!/^[1-9][0-9]{0,15}$/.test(key))
                    continue;
                const client = record(item.sdk);
                accounts.push(account("icqq", "qq", key, accountStatus(client), client?.nickname, undefined));
            }
            else if (adapter.name === "QQBot" && adapter.id === "QQBot") {
                const socket = record(record(item.sdk)?.ws);
                const info = record(item.info);
                const accountId = identifier(info?.id);
                const name = publicText(info?.username, 96);
                if (!accountId || !name)
                    continue;
                const state = socket?.readyState === 1 ? "online" : socket?.readyState === 0 ? "connecting" : "unknown";
                const avatar = typeof info?.avatar === "string" && !info.avatar.startsWith("https://q.qlogo.cn/g?") ? info.avatar : undefined;
                accounts.push(account("qqbot", "qq", accountId, state, name, avatar));
            }
            if (accounts.length >= 64)
                break;
        }
        catch {
            continue;
        }
    }
    return accounts;
}
class RuntimeObservation {
    framework;
    loader;
    config;
    delay = monitorEventLoopDelay({ resolution: 20 });
    remove = [];
    monitoring = false;
    constructor(framework, loader, config) {
        this.framework = framework;
        this.loader = loader;
        this.config = config;
    }
    metricsEnabled(enabled) {
        if (enabled === this.monitoring)
            return;
        this.monitoring = enabled;
        if (enabled) {
            this.delay.reset();
            this.delay.enable();
        }
        else {
            this.delay.disable();
            this.delay.reset();
        }
    }
    observe(event, listener) {
        const bot = host.Bot;
        if (typeof bot?.on !== "function" || typeof bot.off !== "function")
            return;
        bot.on(event, listener);
        this.remove.push(() => bot.off?.(event, listener));
    }
    dispose() {
        this.metricsEnabled(false);
        for (const remove of this.remove.splice(0))
            remove();
    }
    miaoSkipLogin() {
        try {
            const settings = record(this.config?.getConfig("bot"));
            return typeof settings?.skip_login === "boolean" ? settings.skip_login : undefined;
        }
        catch {
            return;
        }
    }
    ready() {
        const bot = host.Bot;
        if (!bot)
            return null;
        if (this.framework === "trss") {
            const value = record(bot.stat)?.online;
            return value === 2 ? true : value === 0 || value === 1 ? false : null;
        }
        if (this.miaoSkipLogin() === true)
            return null;
        return accountStatus(bot) === "online" ? true : null;
    }
    accounts() {
        const bot = host.Bot;
        if (!bot)
            return [];
        if (this.framework === "trss")
            return trssAccounts(bot);
        if (this.miaoSkipLogin() !== false)
            return [];
        const identity = identifier(bot.uin);
        if (!identity || !/^[1-9][0-9]{4,14}$/.test(identity))
            return [];
        return [account("icqq", "qq", identity, accountStatus(bot), bot.nickname, undefined)];
    }
    plugins() {
        if (!Array.isArray(this.loader.priority))
            return [];
        const keys = new Set();
        for (const item of this.loader.priority.slice(0, 1024)) {
            const key = publicText(record(item)?.key, 128);
            if (key && /^[\p{L}\p{N}_.-]+(?:\/[\p{L}\p{N}_.-]+)?$/u.test(key))
                keys.add(key);
            if (keys.size >= 128)
                break;
        }
        const plugins = [...keys].sort().map(name => ({ name, status: "loaded" }));
        if (this.loader.pluginCountMap instanceof Map) {
            for (const name of this.loader.pluginCountMap.keys()) {
                if (plugins.length >= 128)
                    break;
                if (!keys.has(name) && publicText(name, 128) && /^[\p{L}\p{N}_.-]+(?:\/[\p{L}\p{N}_.-]+)?$/u.test(name))
                    plugins.push({ name, status: "unknown" });
            }
        }
        return plugins;
    }
    metrics() {
        if (!this.monitoring)
            return null;
        const memory = process.memoryUsage();
        const cpu = process.cpuUsage();
        const mean = this.delay.mean;
        const result = {
            uptimeSeconds: process.uptime(), rssBytes: memory.rss, heapUsedBytes: memory.heapUsed, heapTotalBytes: memory.heapTotal,
            cpuUserMicros: cpu.user, cpuSystemMicros: cpu.system, eventLoopDelayMs: Number.isFinite(mean) ? mean / 1e6 : null,
        };
        this.delay.reset();
        return result;
    }
    snapshot(allowAccounts) {
        const accounts = allowAccounts ? this.accounts() : [];
        let accountBudget = 40_000;
        const boundedAccounts = accounts.filter(account => {
            accountBudget -= Buffer.byteLength(JSON.stringify(account)) + 1;
            return accountBudget >= 0;
        });
        return {
            ready: this.ready(),
            plugins: this.plugins(),
            redis: host.redis?.isReady === true ? "connected" : host.redis?.isOpen === false ? "disconnected" : "unknown",
            metrics: this.metrics(),
            accounts: boundedAccounts,
        };
    }
}
function options() {
    const token = process.env.TSUKIMI_BRIDGE_TOKEN;
    delete process.env.TSUKIMI_BRIDGE_TOKEN;
    const guoba = guobaGrants(process.env.TSUKIMI_BRIDGE_GUOBA_GRANTS);
    delete process.env.TSUKIMI_BRIDGE_GUOBA_GRANTS;
    if (!token)
        return;
    const url = process.env.TSUKIMI_BRIDGE_URL;
    const instanceId = process.env.TSUKIMI_BRIDGE_INSTANCE_ID;
    const sessionId = process.env.TSUKIMI_BRIDGE_SESSION_ID;
    const framework = process.env.TSUKIMI_BRIDGE_FRAMEWORK;
    const frameworkRoot = process.env.TSUKIMI_BRIDGE_FRAMEWORK_ROOT;
    const port = /^ws:\/\/127\.0\.0\.1:([1-9][0-9]{0,4})\/bridge$/.exec(url ?? "")?.[1];
    if (!url || !port || Number(port) > 65535 || !/^[a-f0-9]{64}$/.test(token)
        || !instanceId || !/^[a-f0-9]{32}$/.test(instanceId)
        || !sessionId || !/^[a-f0-9]{32}$/.test(sessionId)
        || (framework !== "trss" && framework !== "miao")
        || !frameworkRoot || !isAbsolute(frameworkRoot))
        return;
    return { url, token: Buffer.from(token, "hex"), instanceId, sessionId, framework, frameworkRoot, monitoring: process.env.TSUKIMI_BRIDGE_ADVANCED_MONITORING !== "false", guoba };
}
const startup = options();
const runtimeId = randomBytes(16).toString("hex");
const capabilities = (settings) => ["accounts.observe", ...(settings.guoba.size ? ["guoba.config"] : []), ...(settings.framework === "trss" ? ["runtime.lifecycle"] : []), "runtime.snapshot"].sort();
class Connection {
    settings;
    observation;
    socket;
    timer;
    sampleTimer;
    deadlineTimer;
    active = false;
    welcomed = false;
    attempt = 0;
    sequence = 0;
    lifecycleInstalled = false;
    accountsAllowed = false;
    guobaAllowed = false;
    sentChallenge = "";
    expectedServerProof;
    recentRequests = new Set();
    lastResponseAt = 0;
    guoba;
    constructor(settings, observation) {
        this.settings = settings;
        this.observation = observation;
        this.guoba = new GuobaRuntime(settings.frameworkRoot, settings.guoba);
    }
    start() {
        if (this.active)
            return;
        this.active = true;
        this.observation.metricsEnabled(this.settings.monitoring);
        this.connect();
    }
    stop() {
        this.active = false;
        this.welcomed = false;
        clearTimeout(this.timer);
        clearTimeout(this.deadlineTimer);
        clearInterval(this.sampleTimer);
        this.observation.dispose();
        this.socket?.close(1000);
        this.settings.token.fill(0);
    }
    send(message) {
        if (this.socket?.readyState !== WebSocket.OPEN)
            return;
        const encoded = JSON.stringify(message);
        if (Buffer.byteLength(encoded) > MAX_FRAME_BYTES || this.socket.bufferedAmount > MAX_FRAME_BYTES) {
            this.socket.close(4009);
            return;
        }
        this.socket.send(encoded);
    }
    sample(requestId) {
        if (!this.welcomed)
            return;
        if (this.sequence >= Number.MAX_SAFE_INTEGER)
            return this.stop();
        let snapshot;
        try {
            snapshot = this.observation.snapshot(this.accountsAllowed);
        }
        catch {
            this.socket?.close(4008);
            return;
        }
        this.sequence += 1;
        this.send(requestId ? { kind: "response", requestId, seq: this.sequence, snapshot }
            : { kind: "snapshot", seq: this.sequence, snapshot });
    }
    intent(reason) {
        if (!this.welcomed || (reason !== "restart" && reason !== "exit"))
            return;
        if (this.sequence >= Number.MAX_SAFE_INTEGER)
            return this.stop();
        this.sequence += 1;
        this.send({ kind: "event", seq: this.sequence, event: reason === "restart" ? "restart_intent" : "shutdown_intent", source: "framework" });
    }
    connect() {
        if (!this.active)
            return;
        this.welcomed = false;
        this.accountsAllowed = false;
        this.guobaAllowed = false;
        this.sentChallenge = "";
        this.expectedServerProof = undefined;
        this.recentRequests.clear();
        const socket = new WebSocket(this.settings.url);
        this.socket = socket;
        this.deadlineTimer = setTimeout(() => socket.close(4008), 5000);
        this.deadlineTimer.unref();
        socket.addEventListener("message", event => {
            if (this.socket !== socket)
                return;
            try {
                if (typeof event.data !== "string" || Buffer.byteLength(event.data) > MAX_FRAME_BYTES)
                    throw new Error("frame");
                const message = record(JSON.parse(event.data));
                if (!message)
                    throw new Error("message");
                this.message(message);
            }
            catch {
                socket.close(4008);
            }
        });
        socket.addEventListener("error", () => socket.close());
        socket.addEventListener("close", () => {
            if (this.socket !== socket)
                return;
            this.welcomed = false;
            clearTimeout(this.deadlineTimer);
            clearInterval(this.sampleTimer);
            if (!this.active)
                return;
            const wait = Math.min(30_000, 500 * 2 ** Math.min(this.attempt++, 6)) + randomBytes(2).readUInt16LE() % 250;
            this.timer = setTimeout(() => this.connect(), wait);
            this.timer.unref();
        });
    }
    message(message) {
        if (message.kind === "challenge" && !this.welcomed && !this.sentChallenge) {
            if (Object.keys(message).length !== 2 || typeof message.challenge !== "string" || !/^[a-f0-9]{64}$/.test(message.challenge))
                throw new Error("challenge");
            this.sentChallenge = message.challenge;
            const negotiated = capabilities(this.settings);
            const clientNonce = randomBytes(32).toString("hex");
            const input = `tsukimi-bridge-v1\n${message.challenge}\n${this.settings.instanceId}\n${this.settings.sessionId}\n${runtimeId}\n${negotiated.join(",")}\n${clientNonce}`;
            const proof = createHmac("sha256", this.settings.token).update(input).digest("hex");
            this.expectedServerProof = createHmac("sha256", this.settings.token).update(input.replace("tsukimi-bridge-v1\n", "tsukimi-bridge-server-v1\n")).digest();
            this.send({ kind: "hello", protocolVersion: 1, instanceId: this.settings.instanceId, sessionId: this.settings.sessionId, runtimeId, challenge: message.challenge, clientNonce, proof, capabilities: negotiated });
            return;
        }
        if (message.kind === "welcome" && this.sentChallenge && !this.welcomed) {
            const expected = capabilities(this.settings);
            if (Object.keys(message).length !== 6 || message.protocolVersion !== 1 || message.maxMessageBytes !== MAX_FRAME_BYTES || message.heartbeatMs !== 5000
                || typeof message.proof !== "string" || !/^[a-f0-9]{64}$/.test(message.proof)
                || !this.expectedServerProof || !timingSafeEqual(this.expectedServerProof, Buffer.from(message.proof, "hex"))
                || !Array.isArray(message.capabilities) || !message.capabilities.every(value => typeof value === "string" && expected.includes(value))
                || new Set(message.capabilities).size !== message.capabilities.length
                || !message.capabilities.includes("runtime.snapshot"))
                throw new Error("welcome");
            this.welcomed = true;
            this.accountsAllowed = message.capabilities.includes("accounts.observe");
            this.guobaAllowed = message.capabilities.includes("guoba.config");
            this.attempt = 0;
            clearTimeout(this.deadlineTimer);
            if (!this.lifecycleInstalled && message.capabilities.includes("runtime.lifecycle")) {
                this.observation.observe("exit", reason => this.intent(reason));
                this.lifecycleInstalled = true;
            }
            this.sampleTimer = setInterval(() => this.sample(), 2000);
            this.sampleTimer.unref();
            return;
        }
        if (message.kind === "request" && this.welcomed) {
            const requestId = message.requestId;
            if (Object.keys(message).length !== 3 || message.method !== "snapshot.get" || !this.acceptRequest(requestId) || Date.now() - this.lastResponseAt < 100)
                throw new Error("request");
            this.lastResponseAt = Date.now();
            this.sample(requestId);
            return;
        }
        if (message.kind === "guobaRequest" && this.welcomed && this.guobaAllowed) {
            const { requestId, method, pluginId, sha256, params } = message;
            if (Object.keys(message).length !== 6 || !["pluginId", "sha256", "params"].every(key => Object.hasOwn(message, key))
                || !guobaMethod(method) || !this.acceptRequest(requestId))
                throw new Error("request");
            const socket = this.socket;
            const current = () => this.socket === socket && socket?.readyState === WebSocket.OPEN && this.welcomed;
            void this.guoba.run(method, pluginId, sha256, params, current).then(result => {
                if (current())
                    this.send({ kind: "guobaResponse", requestId, method, ...result });
            }).catch(() => {
                if (current())
                    socket?.close(4008);
            });
            return;
        }
        throw new Error("unsupported");
    }
    acceptRequest(requestId) {
        if (typeof requestId !== "string" || !/^[a-f0-9]{32}$/.test(requestId) || this.recentRequests.has(requestId))
            return false;
        this.recentRequests.add(requestId);
        if (this.recentRequests.size > 32)
            this.recentRequests.delete(this.recentRequests.values().next().value);
        return true;
    }
}
let connection;
let starting;
let waitTimer;
async function activate() {
    if (!startup || connection)
        return;
    const loaderUrl = pathToFileURL(join(startup.frameworkRoot, "lib", "plugins", "loader.js")).href;
    const loader = record((await import(loaderUrl)).default);
    if (!loader)
        return;
    const config = startup.framework === "miao"
        ? (await import(pathToFileURL(join(startup.frameworkRoot, "lib", "config", "config.js")).href)).default
        : undefined;
    connection = new Connection(startup, new RuntimeObservation(startup.framework, loader, config));
    connection.start();
}
function ensureStarted() {
    if (starting || !startup)
        return;
    starting = activate().catch(() => { startup.token.fill(0); });
}
if (startup) {
    waitTimer = setInterval(() => {
        if (host.Bot && typeof globalThis.plugin === "function") {
            clearInterval(waitTimer);
            ensureStarted();
        }
    }, 100);
    waitTimer.unref();
}
export default class TsukimiBridge {
    name = "tsukimi-manager-bridge";
    dsc = "Tsukimi runtime observation and opt-in configuration";
    event = "message";
    priority = 10000;
    rule = [];
    task = [];
    init() { clearInterval(waitTimer); ensureStarted(); }
    destroy() { clearInterval(waitTimer); connection?.stop(); }
}
