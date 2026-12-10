import { mount } from "@vue/test-utils";
import { describe, expect, it } from "vitest";
import type { MarketTrust } from "@tsukimi/types";
import { i18n } from "@/i18n";
import TrustDetails from "@/components/market/TrustDetails.vue";

describe("Maintainer scope presentation", () => {
  it("repository trust does not invent per-commit review and escapes untrusted author text", () => {
    const trust: MarketTrust = { state: "verified", mode: "repository", recordId: "fixture", records: [{ id: "fixture", mode: "repository", grantedBy: "<img src=x onerror=alert(1)>", grantedAt: 1, expiresAt: null, reason: "test-only scope", scope: { future: true, allBranches: true }, tests: [] }], revocations: [] };
    const view = mount(TrustDetails, { props: { trust }, global: { plugins: [i18n] } });
    expect(view.find("img").exists()).toBe(false);
    expect(view.text()).toContain("<img src=x onerror=alert(1)>");
    expect(view.text()).not.toContain("Fixed Commit");
    expect(view.findAll("details").length).toBe(2);
  });
  it("unverified listings never render a fabricated maintainer grant", () => {
    const view = mount(TrustDetails, { props: { trust: { state: "unverified", mode: null, recordId: null, records: [], revocations: [] } }, global: { plugins: [i18n] } });
    expect(view.findAll("article").length).toBe(0);
  });
});
