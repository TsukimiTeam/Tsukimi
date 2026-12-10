import assert from "node:assert/strict";
import { test } from "node:test";
import { createDevelopmentMock } from "../../packages/mock/dist/index.js";
import { createHandoffMock, fixtureHostId, fixtureInstanceId } from "../../packages/mock/dist/handoff.js";
import { ApiError, RequestAbortedError, TsukimiClient, withRequestOptions } from "../../packages/sdk/dist/index.js";

function client(scenario) {
  return new TsukimiClient(createHandoffMock("test", scenario));
}

test("explicit handoff fixtures render empty, unknown, and viewer read-only states", async () => {
  assert.deepEqual(await client("empty").instances(), { items: [], cursor: 0, hasMore: false });
  assert.equal((await client("local").instanceProcess(fixtureInstanceId)).state, "unknown");
  assert.equal((await client("viewer").snapshot()).settings, null);
  await assert.rejects(client("viewer").settings(), (error) => error instanceof ApiError && error.status === 403);
});

test("remote scope and offline fixtures never authorize host operations", async () => {
  assert.equal((await client("remote").remoteHost()).hostId, fixtureHostId);
  assert.deepEqual((await client("remote").remoteEvents({ after: 0, limit: 50 })).items, []);
  await assert.rejects(client("offline").health(), (error) => error instanceof ApiError && error.status === 503);
  await assert.rejects(client("local").startInstance(fixtureInstanceId, { confirmed: true }, "fixture-test"),
    (error) => error instanceof ApiError && error.body.code === "TASK_EXECUTOR_UNAVAILABLE");
  await assert.rejects(client("empty").login({ password: "development-fixture-only" }), /No explicit development scenario/);
  assert.throws(() => createHandoffMock("production", "local"), /unavailable in production/);
});

test("session recovery validates the shared DTO only for explicit development cases", async () => {
  const path = "/api/v1/auth/session";
  const reply = { role: "viewer", csrfToken: "development-fixture", expiresAt: 42 };
  const explicit = createDevelopmentMock("test", [{ method: "GET", path, reply }]);
  assert.deepEqual(await new TsukimiClient(explicit).resumeSession(), reply);
  assert.throws(() => createDevelopmentMock("test", [{ method: "GET", path, reply: { role: "viewer" } }]), /violates Session/);
  await assert.rejects(client("viewer").resumeSession(), /No explicit development scenario/);
});

test("mock validates enumerated resource resolution and safe numeric pages", async () => {
  const route = `/api/v1/instances/${fixtureInstanceId}/resource-history`;
  const scenario = { method: "GET", path: `${route}?after=0&limit=20&resolution=hourly`, reply: {
    items: [], cursor: 0, hasMore: false, resolution: "hourly", sampleIntervalSeconds: 30,
    rawRetentionSeconds: 86400, hourlyRetentionSeconds: 2592000,
  } };
  const mock = createDevelopmentMock("test", [scenario]);
  assert.deepEqual(await new TsukimiClient(mock).instanceResourceHistory(fixtureInstanceId,
    { after: 0, limit: 20, resolution: "hourly" }), scenario.reply);
  for (const query of ["resolution=weekly", "after=Infinity", "after=9007199254740992", "limit=1&limit=2"]) {
    assert.throws(() => createDevelopmentMock("test", [{ ...scenario, path: `${route}?${query}` }]), /Invalid development scenario query/);
  }
  const aborted = new TsukimiClient(withRequestOptions(mock, { signal: AbortSignal.abort() }));
  await assert.rejects(aborted.instanceResourceHistory(fixtureInstanceId),
    (error) => error instanceof RequestAbortedError && !error.dispatched);
});
