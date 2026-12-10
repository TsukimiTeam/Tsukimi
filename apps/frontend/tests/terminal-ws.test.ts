import { describe, expect, it, vi } from "vitest";
import { ApiError, TransportError, watchEvents, type ApiRequest, type Transport } from "@tsukimi/sdk";
import type { EventPage, Snapshot } from "@tsukimi/types";
import { chunkUtf8Text } from "@/utils/validation";
import { utf8ByteLength } from "@/utils/format";

describe("WebSocket / EventSync disconnect, reconnect & RESYNC_REQUIRED recovery", () => {
  it("recovers automatically after transient disconnect and handles 409 RESYNC_REQUIRED with fresh snapshot", async () => {
    let eventCall = 0;
    let snapshotCall = 0;

    const snapshotA: Snapshot = {
      cursor: 10,
      settings: null,
      instances: [],
      tasks: [],
    };
    const snapshotB: Snapshot = {
      cursor: 25,
      settings: null,
      instances: [],
      tasks: [],
    };

    const transport: Transport = {
      async request<Result>(req: ApiRequest): Promise<Result> {
        if (req.path === "/api/v1/snapshot") {
          snapshotCall++;
          return (snapshotCall === 1 ? snapshotA : snapshotB) as Result;
        }
        if (req.path.startsWith("/api/v1/events")) {
          eventCall++;
          if (eventCall === 1) {
            throw new TransportError("TRANSPORT_UNAVAILABLE", "Simulated network drop", true);
          }
          if (eventCall === 2) {
            throw new ApiError(409, {
              code: "RESYNC_REQUIRED",
              message: "Cursor behind retention",
              detail: null,
              retryable: false,
              suggestedActions: ["resync"],
              requestId: "req-resync",
            });
          }
          const page: EventPage = { items: [], cursor: 25, hasMore: false };
          return page as Result;
        }
        throw new Error(`Unexpected request ${req.path}`);
      },
    };

    const controller = new AbortController();
    const observed: string[] = [];

    for await (const update of watchEvents(
      transport,
      { kind: "local" },
      { signal: controller.signal, pollIntervalMs: 50, maxRetries: 4 },
    )) {
      observed.push(update.kind);
      if (update.kind === "snapshot" && snapshotCall === 2) {
        controller.abort();
        break;
      }
    }

    expect(observed).toEqual(["snapshot", "reconnecting", "resync", "snapshot"]);
    expect(snapshotCall).toBe(2);
  });

  it("serializes UTF-8 terminal chunks <= 4096 bytes and halts queue on unknown receipt without replay", async () => {
    const payload = "月见终端测试输入_".repeat(400);
    const chunks = chunkUtf8Text(payload, 4096);
    expect(chunks.length).toBeGreaterThanOrEqual(2);
    for (const chunk of chunks) {
      expect(utf8ByteLength(chunk)).toBeLessThanOrEqual(4096);
    }

    const keys = new Set<string>();
    const send = vi.fn(async (_chunk: string, key: string) => {
      expect(keys.has(key)).toBe(false);
      keys.add(key);
      return {
        sessionId: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        deliveryState: keys.size === 1 ? ("queued" as const) : ("unknown" as const),
        errorCode: null,
      };
    });

    const queue = [...chunks];
    let haltedOnUnknown = false;
    while (queue.length > 0) {
      const next = queue.shift()!;
      const receipt = await send(next, crypto.randomUUID());
      if (receipt.deliveryState !== "queued") {
        haltedOnUnknown = true;
        queue.length = 0;
        break;
      }
    }

    expect(haltedOnUnknown).toBe(true);
    expect(send).toHaveBeenCalledTimes(2);
  });
});
