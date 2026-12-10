async function observeInstance(identifier) {
  if (document.readyState === "loading") {
    await new Promise((resolve) => document.addEventListener("DOMContentLoaded", resolve, { once: true }));
  }
  async function read(suffix) {
    const reply = await globalThis.__TAURI__.core.invoke("api_request", {
      request: { method: "GET", path: `/api/v1/instances/${identifier}/${suffix}` },
    });
    if (reply.status !== 200) throw new Error("Instance IPC probe failed");
    return reply.body;
  }
  let cursor = 0;
  let observed = 0;
  let attached;
  try {
    while (true) {
      const instance = await read("process");
      if (instance.state !== "running" || !instance.process || !/^[a-f0-9]{32}$/.test(instance.sessionId)) {
        throw new Error("No running test session");
      }
      const identity = `${instance.sessionId}:${instance.generation}`;
      if (attached && attached !== identity) throw new Error("Test session changed");
      attached = identity;
      const page = await read(`logs?after=${cursor}&limit=64`);
      if (!Number.isSafeInteger(page.cursor) || page.cursor < cursor || !Array.isArray(page.items)) {
        throw new Error("Invalid test cursor");
      }
      cursor = page.cursor;
      for (const entry of page.items) {
        if (entry.sessionId === instance.sessionId && entry.text.length) observed = Math.max(observed, entry.seq);
      }
      if (observed > 0) document.title = `Tsukimi instance-probe:${identifier}:${attached}:${observed}`;
      await new Promise((resolve) => setTimeout(resolve, page.hasMore ? 0 : 200));
    }
  } catch {
    document.title = "Tsukimi instance-probe-failed";
  }
}
