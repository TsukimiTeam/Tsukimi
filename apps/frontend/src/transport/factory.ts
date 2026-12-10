import {
  DesktopRemoteTransport,
  DesktopTransport,
  HttpTransport,
  TsukimiClient,
  type Transport,
} from "@tsukimi/sdk";
import type { Session } from "@tsukimi/types";
import { getDesktopInvoke, getDesktopRemoteInvoke, isTauriDesktop } from "./tauri";

export type TransportKind =
  | "desktop-local"
  | "desktop-remote"
  | "web-loopback"
  | "web-remote-https"
  | "custom-test";

export interface TransportBundle {
  kind: TransportKind;
  transport: Transport;
  client: TsukimiClient;
  desktopRemote?: DesktopRemoteTransport;
  origin: string;
}

export function createPrimaryTransport(options: {
  onSession?: (session: Session) => void;
  injectedTransport?: Transport;
}): TransportBundle {
  if (options.injectedTransport) {
    return {
      kind: "custom-test",
      transport: options.injectedTransport,
      client: new TsukimiClient(options.injectedTransport),
      origin: "test://injected",
    };
  }

  // Native Desktop (Tauri IPC — current user local owner)
  if (isTauriDesktop()) {
    const invoke = getDesktopInvoke();
    if (!invoke) {
      throw new Error("Tauri desktop IPC bridge is unavailable");
    }
    const transport = new DesktopTransport(invoke);
    return {
      kind: "desktop-local",
      transport,
      client: new TsukimiClient(transport),
      origin: "ipc://local-owner",
    };
  }

  // Web Browser (Loopback HTTP or Same-Origin HTTPS Remote)
  const origin = window.location.origin;
  const isHttps = window.location.protocol === "https:";
  const httpOptions = options.onSession
    ? { baseUrl: origin, onSession: options.onSession }
    : { baseUrl: origin };
  const transport = new HttpTransport(httpOptions);
  return {
    kind: isHttps ? "web-remote-https" : "web-loopback",
    transport,
    client: new TsukimiClient(transport),
    origin,
  };
}

export function createDesktopRemoteBundle(hostName: string): TransportBundle {
  const invoke = getDesktopRemoteInvoke();
  if (!invoke) {
    throw new Error("Desktop remote host transport requires Tauri desktop shell");
  }
  const desktopRemote = new DesktopRemoteTransport(invoke, hostName);
  return {
    kind: "desktop-remote",
    transport: desktopRemote,
    client: new TsukimiClient(desktopRemote),
    desktopRemote,
    origin: `desktop-remote://${hostName}`,
  };
}
