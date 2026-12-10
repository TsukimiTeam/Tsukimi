import { createHandoffMock, handoffScenarios } from "../packages/mock/dist/handoff.js";
import { ApiError, TsukimiClient } from "../packages/sdk/dist/index.js";

const scenario = process.argv[2] ?? "local";
if (!handoffScenarios.includes(scenario)) throw new Error(`Choose one scenario: ${handoffScenarios.join(", ")}`);
const client = new TsukimiClient(createHandoffMock("development", scenario));
try {
  console.log(JSON.stringify({ developmentOnly: true, scenario, snapshot: scenario === "remote" ? await client.remoteSnapshot()
    : scenario === "offline" ? await client.health() : await client.snapshot() }, null, 2));
} catch (error) {
  if (scenario !== "offline" || !(error instanceof ApiError)) throw error;
  console.log(JSON.stringify({ developmentOnly: true, scenario, status: error.status, code: error.body.code }));
}
