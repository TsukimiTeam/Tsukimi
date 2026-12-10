import eslint from "@eslint/js";
import typescript from "typescript-eslint";
import pluginVue from "eslint-plugin-vue";

export default [
  { ignores: ["dist/**", "node_modules/**", "coverage/**"] },
  eslint.configs.recommended,
  ...typescript.configs.recommended,
  ...pluginVue.configs["flat/recommended"],
  {
    files: ["**/*.vue"],
    languageOptions: {
      parserOptions: {
        parser: typescript.parser,
      },
    },
  },
  {
    languageOptions: {
      globals: Object.fromEntries(
        [
          "window",
          "document",
          "navigator",
          "location",
          "localStorage",
          "sessionStorage",
          "crypto",
          "console",
          "URL",
          "URLSearchParams",
          "fetch",
          "Headers",
          "Request",
          "Response",
          "AbortController",
          "AbortSignal",
          "WebSocket",
          "TextDecoder",
          "TextEncoder",
          "structuredClone",
          "setTimeout",
          "clearTimeout",
          "setInterval",
          "clearInterval",
          "requestAnimationFrame",
          "cancelAnimationFrame",
          "ResizeObserver",
          "Blob",
          "HTMLElement",
          "HTMLInputElement",
          "HTMLTextAreaElement",
          "HTMLSelectElement",
          "HTMLButtonElement",
          "KeyboardEvent",
          "MouseEvent",
          "MessageEvent",
          "Event",
          "MediaQueryListEvent",
          "matchMedia",
        ].map((name) => [name, "readonly"]),
      ),
    },
    rules: {
      "@typescript-eslint/no-explicit-any": "error",
      "@typescript-eslint/no-unused-vars": ["error", { argsIgnorePattern: "^_", varsIgnorePattern: "^_" }],
      "vue/multi-word-component-names": "off",
      "vue/max-attributes-per-line": "off",
      "vue/singleline-html-element-content-newline": "off",
      "vue/html-self-closing": "off",
      "vue/no-v-html": "error",
      "no-restricted-properties": ["error", ...["mergeLocaleMessage", "mergeDateTimeFormat", "mergeNumberFormat"].map((property) => ({
        property,
        message: "Use the compiled, allowlisted locale bundles. Dynamic locale merges are not supported.",
      }))],
    },
  },
];
