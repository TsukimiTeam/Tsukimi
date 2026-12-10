import assert from "node:assert/strict";
import { createHash, randomBytes, randomUUID } from "node:crypto";
import { request } from "node:http";
import { eventStreamUrl, parseStreamFrame } from "../../packages/sdk/dist/index.js";

export async function checkActualEventStream({ origin, cookie, cursor, client, assertVisible, check }) {
  const current = await check("Settings", client.settings());
  const key = randomBytes(16).toString("base64");
  const endpoint = new URL(eventStreamUrl(origin, cursor));
  endpoint.protocol = "http:";
  const expectedAccept = createHash("sha1").update(key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").digest("base64");
  return new Promise((resolve, reject) => {
    let socket;
    let upgrade;
    let finished = false;
    let frames = 0;
    let markerRevision = null;
    let pending = Buffer.alloc(0);
    const seenRevisions = new Set();
    const finish = (error) => {
      if (finished) return;
      finished = true;
      clearTimeout(deadline);
      socket?.destroy();
      upgrade?.destroy();
      if (error) reject(error); else resolve(frames);
    };
    const deadline = setTimeout(() => finish(new Error("Actual WebSocket did not reach the later settings marker")), 12000);
    const maybeDone = () => {
      if (markerRevision !== null && seenRevisions.has(markerRevision)) finish();
    };
    const receive = (chunk) => {
      if (finished) return;
      try {
        pending = Buffer.concat([pending, chunk]);
        assert.ok(pending.length <= 512 * 1024, "Actual WebSocket exceeded the bounded acceptance buffer");
        while (pending.length >= 2 && !finished) {
          assert.equal(pending[0], 0x81, "Expected an unfragmented text event frame");
          assert.equal(pending[1] & 0x80, 0, "Server frame must not be masked");
          let length = pending[1] & 0x7f;
          let offset = 2;
          if (length === 126) {
            if (pending.length < 4) return;
            length = pending.readUInt16BE(2);
            offset = 4;
          } else if (length === 127) {
            if (pending.length < 10) return;
            const wideLength = pending.readBigUInt64BE(2);
            assert.ok(wideLength <= 256n * 1024n, "Actual WebSocket frame exceeds its SDK bound");
            length = Number(wideLength);
            offset = 10;
          }
          assert.ok(length <= 256 * 1024, "Actual WebSocket frame exceeds its SDK bound");
          if (pending.length < offset + length) return;
          const message = parseStreamFrame(pending.subarray(offset, offset + length).toString("utf8"));
          pending = pending.subarray(offset + length);
          frames++;
          assert.ok(frames <= 1000, "Actual WebSocket did not reach a bounded marker");
          assert.notEqual(message.kind, "resync", "The bounded live test requires a current snapshot cursor");
          if (message.kind === "event") {
            assertVisible(message.event);
            if (message.event.type === "settings.updated") seenRevisions.add(message.event.data.revision);
          }
          maybeDone();
        }
      } catch (error) {
        finish(error);
      }
    };
    upgrade = request(endpoint, { headers: {
      Origin: origin, Cookie: cookie, Connection: "Upgrade", Upgrade: "websocket",
      "Sec-WebSocket-Version": "13", "Sec-WebSocket-Key": key,
    } });
    upgrade.on("error", finish);
    upgrade.on("response", (response) => {
      response.resume();
      finish(new Error(`Actual WebSocket upgrade refused with HTTP ${response.statusCode}`));
    });
    upgrade.on("upgrade", (response, connected, head) => {
      socket = connected;
      try {
        assert.equal(response.statusCode, 101);
        assert.equal(response.headers["sec-websocket-accept"], expectedAccept);
      } catch (error) {
        finish(error);
        return;
      }
      socket.on("error", finish);
      socket.on("close", () => { if (!finished) finish(new Error("Actual WebSocket closed before the visible marker")); });
      socket.on("data", receive);
      if (head.length) receive(head);
      if (finished) return;
      check("Settings", client.updateSettings({ revision: current.revision, locale: current.locale }, randomUUID()))
        .then((updated) => { markerRevision = updated.revision; maybeDone(); }, finish);
    });
    upgrade.end();
  });
}
