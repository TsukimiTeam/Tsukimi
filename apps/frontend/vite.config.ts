import path from "node:path";
import { fileURLToPath } from "node:url";
import vue from "@vitejs/plugin-vue";
import { defineConfig, type ProxyOptions } from "vite";
import { releaseIndex } from "./release-index.ts";

const rootDir = path.dirname(fileURLToPath(import.meta.url));
const backendTarget = process.env.TSUKIMI_DEV_SERVER ?? "";

function createBackendProxy(target: string): Record<string, ProxyOptions> | undefined {
  if (!target) return undefined;
  const parsed = new URL(target);
  const exactOrigin = parsed.origin;
  const exactHost = parsed.host;
  return {
    "/api/v1": {
      target: exactOrigin,
      changeOrigin: true,
      ws: true,
      configure(proxy) {
        proxy.on("proxyReq", (proxyReq) => {
          proxyReq.setHeader("host", exactHost);
          proxyReq.setHeader("origin", exactOrigin);
          proxyReq.removeHeader("forwarded");
          proxyReq.removeHeader("x-forwarded-for");
          proxyReq.removeHeader("x-forwarded-host");
          proxyReq.removeHeader("x-forwarded-proto");
        });
        proxy.on("proxyReqWs", (proxyReq) => {
          proxyReq.setHeader("host", exactHost);
          proxyReq.setHeader("origin", exactOrigin);
          proxyReq.removeHeader("forwarded");
          proxyReq.removeHeader("x-forwarded-for");
          proxyReq.removeHeader("x-forwarded-host");
          proxyReq.removeHeader("x-forwarded-proto");
        });
      },
    },
  };
}

export default defineConfig(() => {
  const proxy = createBackendProxy(backendTarget);
  const evidence = process.env.TSUKIMI_RELEASE_WEB_INDEX;
  return {
    root: rootDir,
    plugins: [vue(), ...(evidence ? [releaseIndex(path.resolve(rootDir, "../.."), evidence)] : [])],
    resolve: {
      alias: {
        "@": path.resolve(rootDir, "src"),
      },
    },
    server: {
      host: "127.0.0.1",
      port: 5173,
      strictPort: false,
      ...(proxy ? { proxy } : {}),
    },
    build: {
      outDir: "dist",
      emptyOutDir: true,
      target: ["es2022", "edge109", "safari16", "chrome109"],
      sourcemap: false,
      cssCodeSplit: true,
      rollupOptions: {
        output: {
          manualChunks(id) {
            if (id.includes("@xterm/")) return "xterm";
            if (id.includes("lucide-vue-next")) return "icons";
            if (
              id.includes("vue-i18n") ||
              id.includes("vue-router") ||
              id.includes("pinia") ||
              id.includes("node_modules/vue")
            ) {
              return "vendor-vue";
            }
            return undefined;
          },
        },
      },
    },
  };
});
