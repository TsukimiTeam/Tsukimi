import eslint from "@eslint/js";
import typescript from "typescript-eslint";

export default [
  { ignores: ["**/dist/**", "**/node_modules/**", "packages/*/src/generated.ts", "packages/sdk/src/event-types.ts", "tests/phase00/**"] },
  eslint.configs.recommended,
  ...typescript.configs.recommended,
  {
    languageOptions: {
      globals: Object.fromEntries([
        "process", "console", "URL", "URLSearchParams", "Buffer", "setTimeout", "clearTimeout", "setInterval", "clearInterval",
        "fetch", "Headers", "Request", "Response", "AbortController", "AbortSignal", "WebSocket",
        "TextDecoder", "TextEncoder", "structuredClone",
      ].map((name) => [name, "readonly"])),
    },
  },
  {
    files: ["tests/phase03/*.cjs"],
    languageOptions: { sourceType: "commonjs" },
    rules: { "@typescript-eslint/no-require-imports": ["error", { allow: ["^node:"] }] },
  },
];
