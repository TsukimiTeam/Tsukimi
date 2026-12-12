import { validateRootPreference } from "./validation";

export function joinInstallPath(parent: string, name: string): string {
  const windows = /^[a-z]:[\\/]/i.test(parent);
  const base = windows ? parent.replaceAll("/", "\\") : parent;
  return base.replace(/[\\/]+$/, "") + (windows ? "\\" : "/") + name;
}

export function suggestedFolder(name: string, framework: string): string {
  const cleaned = name.trim().replace(/[<>:"/\\|?*]/g, "-").replace(/[. ]+$/, "");
  return cleaned && !validateRootPreference(cleaned) ? cleaned : (framework === "miao" ? "Miao-Yunzai" : "TRSS-Yunzai");
}

export function validInstallPath(path: string): boolean {
  return /^(?:[a-z]:[\\/]|\/).+/i.test(path) && !validateRootPreference(path);
}
