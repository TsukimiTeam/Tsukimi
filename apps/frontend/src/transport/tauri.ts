import type { DesktopInvoke, DesktopRemoteInvoke } from "@tsukimi/sdk";

export interface DesktopFeatures {
  nativeDialogs: boolean;
  openDirectories: boolean;
  closePreferences: boolean;
  autostart?: boolean;
  notifications?: boolean;
  storagePaths?: boolean;
}

export interface DesktopStoragePaths {
  dataRoot: string;
  runtimeRoot: string;
  projectRoot: string;
}

export type DesktopCloseBehavior = "tray" | "keepDaemon" | "stopOwner";
export type DesktopAutostart = "off" | "configured" | "conflict";

export interface DesktopUpdateStatus {
  enabled: boolean;
  flavor: "installed" | "portable";
  currentVersion: string;
  phase: "unsupported" | "idle" | "checking" | "available" | "upToDate" | "downloading" | "stopping" | "snapshotting" | "probing" | "restarting" | "activated" | "failed" | "interrupted" | "cancelled";
  version: string | null;
  revision: string | null;
  bytes: number;
  totalBytes: number | null;
  errorCode: string | null;
}

export async function desktopAction(action: { operation: "capabilities" }): Promise<DesktopFeatures>;
export async function desktopAction(action: { operation: "storagePaths" }): Promise<DesktopStoragePaths>;
export async function desktopAction(action: { operation: "pickDirectory" | "pickFile" }): Promise<string | null>;
export async function desktopAction(action: { operation: "getCloseBehavior" } | { operation: "setCloseBehavior"; behavior: DesktopCloseBehavior }): Promise<DesktopCloseBehavior>;
export async function desktopAction(action: { operation: "getAutostart" } | { operation: "setAutostart"; enabled: boolean }): Promise<DesktopAutostart>;
export async function desktopAction(action: { operation: "notify"; notice: "test" | "taskFailed" | "instanceFailed" }): Promise<boolean>;
export async function desktopAction(action: { operation: "openLogs" } | { operation: "openProject"; instanceId: string }): Promise<null>;
export async function desktopAction(action: { operation: "updateStatus" | "updateCheck" }): Promise<DesktopUpdateStatus>;
export async function desktopAction(action: { operation: "updateApply"; revision: string; confirmed: true } | { operation: "updateUiReady" | "updateCancel" }): Promise<null>;
export async function desktopAction(action: { operation: string }): Promise<unknown> {
  const invoke = window.__TAURI__?.core?.invoke;
  if (!invoke) throw new Error("DESKTOP_SHELL_UNAVAILABLE");
  return invoke("desktop_request", { action });
}

interface GlobalTauriCore {
  invoke: (command: string, args?: Record<string, unknown>) => Promise<unknown>;
}

interface GlobalTauri {
  core?: GlobalTauriCore;
}

declare global {
  interface Window {
    __TAURI__?: GlobalTauri;
  }
}

export function isTauriDesktop(): boolean {
  return typeof window !== "undefined" && typeof window.__TAURI__?.core?.invoke === "function";
}

export function getDesktopInvoke(): DesktopInvoke | null {
  const invoke = window.__TAURI__?.core?.invoke;
  if (typeof invoke !== "function") return null;
  return (command, args) => invoke(command, args) as ReturnType<DesktopInvoke>;
}

export function getDesktopRemoteInvoke(): DesktopRemoteInvoke | null {
  const invoke = window.__TAURI__?.core?.invoke;
  if (typeof invoke !== "function") return null;
  return (command, args) => invoke(command, args) as ReturnType<DesktopRemoteInvoke>;
}
