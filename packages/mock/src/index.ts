import { ApiError, RequestAbortedError, type Transport, type ApiRequest, type RequestOptions } from "@tsukimi/sdk";
import { Ajv2020, type ValidateFunction } from "ajv/dist/2020.js";
import { definitions, operations } from "./generated.js";

interface MockRoute {
  method: ApiRequest["method"];
  path: string;
}

export type MockScenario = MockRoute & ({ reply: unknown; error?: never }
  | { reply?: never; error: { status: number; body: ApiError["body"] } });

export interface MockOptions {
  hostPlatform?: "windows" | "unix";
}

function isAbsoluteProjectPath(value: string, platform: MockOptions["hostPlatform"]): boolean {
  if (platform === "unix") return value.startsWith("/");
  if (platform !== "windows") return false;
  if (value.startsWith("\\\\?\\") && /^[A-Za-z]:/.test(value.slice(4))) {
    return /^[A-Za-z]:[\\/]/.test(value.slice(4));
  }
  return /^(?:[A-Za-z]:[\\/]|[\\/]{2}[^\\/]+[\\/][^\\/]+)/.test(value);
}

const credentialFragments = ["PASSWORD", "TOKEN", "SECRET", "CREDENTIAL"];
const reservedEnvironmentKeys = new Set([
  "PATH", "PATHEXT", "NODE_OPTIONS", "NODE_PATH", "COMSPEC", "SYSTEMROOT", "WINDIR", "HOME",
  "USERPROFILE", "PM2_HOME", "APP_TYPE", "PUPPETEER_EXECUTABLE_PATH", "PUPPETEER_SKIP_DOWNLOAD",
]);
const reservedEnvironmentPrefixes = ["LD_", "DYLD_", "GIT_", "TSUKIMI_"];

function isOrdinaryEnvironmentKey(name: string): boolean {
  const upper = name.toUpperCase();
  return !reservedEnvironmentKeys.has(upper) && !reservedEnvironmentPrefixes.some((prefix) => upper.startsWith(prefix))
    && !credentialFragments.some((fragment) => upper.includes(fragment));
}

function isPermittedProjectFile(path: string): boolean {
  if (path === ".") return true;
  const parts = path.split("/");
  return parts.length <= 64 && parts.every((part) => {
    const upper = part.toUpperCase();
    const stem = upper.split(".")[0] ?? "";
    return !part.startsWith(".") && !/[<>"|?*]/.test(part)
      && !/^(?:CON|PRN|AUX|NUL|CONIN\$|CONOUT\$|(?:COM|LPT)[0-9¹²³])$/.test(stem.trimEnd())
      && !["NODE_MODULES", "DATA", "CONFIG", "LOGS"].includes(upper)
      && ![...credentialFragments, "COOKIE", "ACCOUNT"].some((fragment) => stem.includes(fragment));
  });
}

export function createDevelopmentMock(mode: "test" | "development", scenarios: readonly MockScenario[], options: MockOptions = {}): Transport {
  if (mode !== "test" && mode !== "development") throw new Error("Mock transport is unavailable in production");
  if (options.hostPlatform !== undefined && options.hostPlatform !== "windows" && options.hostPlatform !== "unix") {
    throw new Error("Unknown development scenario hostPlatform");
  }
  const ajv = new Ajv2020({ strict: true });
  const encoder = new TextEncoder();
  ajv.addKeyword({ keyword: "maxUtf8Bytes", type: "string", schemaType: "number",
    validate: (limit: number, value: string) => encoder.encode(value).byteLength <= limit });
  ajv.addKeyword({ keyword: "nativeAbsolutePath", type: "string", schemaType: "boolean",
    validate: (required: boolean, value: string) => !required || isAbsoluteProjectPath(value, options.hostPlatform) });
  ajv.addKeyword({ keyword: "validProxyUrl", type: "string", schemaType: "boolean", validate: (required: boolean, value: string) => {
    if (!required) return true;
    try {
      const url = new URL(value);
      return ["http:", "https:", "socks5:", "socks5h:"].includes(url.protocol) && !!url.hostname
        && !url.username && !url.password && !url.search && !url.hash && ["", "/"].includes(url.pathname);
    } catch { return false; }
  } });
  ajv.addKeyword({ keyword: "uniqueProviders", type: "array", schemaType: "boolean",
    validate: (required: boolean, value: readonly { provider?: unknown }[]) => !required || new Set(value.map((entry) => entry?.provider)).size === value.length });
  ajv.addKeyword({ keyword: "validArtifactUrl", type: "string", schemaType: "boolean", validate: (required: boolean, value: string) => {
    if (!required) return true;
    try {
      const url = new URL(value);
      return url.protocol === "https:" && !!url.hostname && !url.username && !url.password && !url.search && !url.hash;
    } catch { return false; }
  } });
  ajv.addKeyword({ keyword: "ordinaryEnvironmentKey", type: "string", schemaType: "boolean",
    validate: (required: boolean, name: string) => !required || isOrdinaryEnvironmentKey(name) });
  ajv.addKeyword({ keyword: "orderedRestartDelays", type: "object", schemaType: "boolean",
    validate: (required: boolean, policy: { baseDelayMs: number; maxDelayMs: number }) => !required || policy.maxDelayMs >= policy.baseDelayMs });
  ajv.addKeyword({ keyword: "permittedProjectFile", type: "string", schemaType: "boolean",
    validate: (required: boolean, path: string) => !required || isPermittedProjectFile(path) });
  const byteLimited = <Schema extends { maxLength: number }>(schema: Schema) => ({ ...schema, maxUtf8Bytes: schema.maxLength });
  const filePath = <Schema extends object>(schema: Schema) => ({ ...schema, type: "string", permittedProjectFile: true });
  const forbiddenPrefix = options.hostPlatform === "windows" ? "^[\\\\/]"
    : options.hostPlatform === "unix" ? "^[A-Za-z]:[\\\\/]" : "^(?:[A-Za-z]:)?[\\\\/]";
  const mockDefinitions = { ...definitions,
    RootPreference: { ...byteLimited(definitions.RootPreference), not: { type: "string", pattern: forbiddenPrefix } },
    SetupRequest: { ...definitions.SetupRequest, properties: { ...definitions.SetupRequest.properties,
      password: byteLimited(definitions.SetupRequest.properties.password) } },
    LoginRequest: { ...definitions.LoginRequest, properties: { ...definitions.LoginRequest.properties,
      password: byteLimited(definitions.LoginRequest.properties.password) } },
    InstanceInput: { ...definitions.InstanceInput, properties: { ...definitions.InstanceInput.properties,
      name: byteLimited(definitions.InstanceInput.properties.name),
      framework: byteLimited(definitions.InstanceInput.properties.framework),
      projectPath: { ...byteLimited(definitions.InstanceInput.properties.projectPath), nativeAbsolutePath: true } } },
    RuntimeRegisterInput: { ...definitions.RuntimeRegisterInput, properties: { ...definitions.RuntimeRegisterInput.properties,
      executablePath: { ...byteLimited(definitions.RuntimeRegisterInput.properties.executablePath), nativeAbsolutePath: true } } },
    RuntimeBindingsInput: { ...definitions.RuntimeBindingsInput, properties: { ...definitions.RuntimeBindingsInput.properties,
      bindings: { ...definitions.RuntimeBindingsInput.properties.bindings, uniqueProviders: true } } },
    ProxyEndpoint: { ...definitions.ProxyEndpoint, properties: { ...definitions.ProxyEndpoint.properties,
      url: { ...byteLimited(definitions.ProxyEndpoint.properties.url), validProxyUrl: true } } },
    NetworkSourceOverride: { ...definitions.NetworkSourceOverride, properties: { ...definitions.NetworkSourceOverride.properties,
      url: { ...byteLimited(definitions.NetworkSourceOverride.properties.url), validArtifactUrl: true } } },
    InstanceName: byteLimited(definitions.InstanceName),
    InstanceProjectPath: { ...byteLimited(definitions.InstanceProjectPath), nativeAbsolutePath: true },
    ProjectRelativePath: byteLimited(definitions.ProjectRelativePath),
    InstanceConfiguration: { ...definitions.InstanceConfiguration, properties: { ...definitions.InstanceConfiguration.properties,
      notes: byteLimited(definitions.InstanceConfiguration.properties.notes), icon: byteLimited(definitions.InstanceConfiguration.properties.icon),
      arguments: { ...definitions.InstanceConfiguration.properties.arguments, items: byteLimited(definitions.InstanceConfiguration.properties.arguments.items) } } },
    InstanceEnvironment: { ...definitions.InstanceEnvironment,
      propertyNames: { ...definitions.InstanceEnvironment.propertyNames, ordinaryEnvironmentKey: true },
      additionalProperties: byteLimited(definitions.InstanceEnvironment.additionalProperties) },
    RestartPolicy: { ...definitions.RestartPolicy, orderedRestartDelays: true },
    InstanceLogEntry: { ...definitions.InstanceLogEntry, properties: { ...definitions.InstanceLogEntry.properties,
      text: byteLimited(definitions.InstanceLogEntry.properties.text) } },
    TerminalInput: { ...definitions.TerminalInput, properties: { ...definitions.TerminalInput.properties,
      input: byteLimited(definitions.TerminalInput.properties.input) } },
    FileListInput: { ...definitions.FileListInput, properties: { ...definitions.FileListInput.properties,
      path: filePath(definitions.FileListInput.properties.path) } },
    FileReadInput: { ...definitions.FileReadInput, properties: { ...definitions.FileReadInput.properties,
      path: filePath(definitions.FileReadInput.properties.path) } },
    FileWriteInput: { ...definitions.FileWriteInput, properties: { ...definitions.FileWriteInput.properties,
      path: filePath(definitions.FileWriteInput.properties.path), content: byteLimited(definitions.FileWriteInput.properties.content) } },
    FileReadResult: { ...definitions.FileReadResult, properties: { ...definitions.FileReadResult.properties,
      content: byteLimited(definitions.FileReadResult.properties.content) } },
  };
  const validators = new Map<string, ValidateFunction>();
  function validate(name: string, value: unknown) {
    const check = validators.get(name) ?? ajv.compile({ $ref: `#/$defs/${name}`, $defs: mockDefinitions });
    validators.set(name, check);
    if (!check(value)) throw new Error(`Development scenario violates ${name} (hostPlatform=${options.hostPlatform ?? "relative-only"}): ${ajv.errorsText(check.errors)}`);
  }
  const entries = scenarios.map((scenario) => {
    const [pathname] = scenario.path.split("?");
    const segments = pathname?.split("/");
    const operation = operations.find((entry) => {
      const expected = entry.path.split("/");
      const pathParameters: Record<string, object> = entry.pathParameters;
      return entry.method === scenario.method && segments?.length === expected.length && expected.every((segment, index) => {
        const parameter = /^\{([A-Za-z][A-Za-z0-9]*)\}$/.exec(segment);
        if (!parameter) return segments[index] === segment;
        const schema = pathParameters[parameter[1] ?? ""];
        return schema !== undefined && ajv.validate(schema, segments[index]);
      });
    });
    if (!operation) throw new Error("Development scenario references an unknown OpenAPI route");
    if (Object.hasOwn(scenario, "reply") === Object.hasOwn(scenario, "error")) {
      throw new Error("Development scenario requires exactly one explicit reply or error");
    }
    const parameters = new URL(scenario.path, "http://localhost").searchParams;
    const received = new Set<string>();
    const querySchemas: Record<string, object> = operation.queries;
    for (const [field, text] of parameters) {
      const schema = querySchemas[field];
      const numeric = schema && "type" in schema && schema.type === "integer";
      if (!schema || received.has(field) || numeric && (!/^\d+$/.test(text) || !Number.isSafeInteger(Number(text)))
        || !ajv.validate(schema, numeric ? Number(text) : text)) throw new Error("Invalid development scenario query");
      received.add(field);
    }
    if (Object.hasOwn(scenario, "error")) {
      const failure = scenario.error;
      if (!failure || !Number.isInteger(failure.status) || failure.status < 400 || failure.status > 599) {
        throw new Error("Invalid development scenario error status");
      }
      validate("ApiErrorBody", failure.body);
    } else validate(operation.response, scenario.reply);
    return { operation, scenario: structuredClone(scenario) };
  });
  return {
    async request<Result>(request: ApiRequest, requestOptions?: RequestOptions): Promise<Result> {
      if (requestOptions?.signal?.aborted) throw new RequestAbortedError("aborted", false);
      const entry = entries.find(({ scenario }) => scenario.method === request.method && scenario.path === request.path);
      if (!entry) throw new Error(`No explicit development scenario for ${request.method} ${request.path}`);
      const { operation, scenario } = entry;
      if (operation.body) validate(operation.body, request.body);
      else if (request.body !== undefined) throw new Error("Unexpected development scenario request body");
      if (operation.idempotent && !/^[!-~]{1,128}$/.test(request.idempotencyKey ?? "")) throw new Error("Invalid Idempotency-Key");
      if (scenario.error) throw new ApiError(scenario.error.status, structuredClone(scenario.error.body));
      return structuredClone(scenario.reply) as Result;
    },
  };
}
