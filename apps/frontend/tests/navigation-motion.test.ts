import { beforeEach, describe, expect, it } from "vitest";
import { createPinia, setActivePinia } from "pinia";
import { defineComponent, h, onMounted } from "vue";
import { flushPromises, mount } from "@vue/test-utils";
import { createMemoryHistory, createRouter } from "vue-router";
import { useThemeStore } from "@/stores/theme";
import RouteViewport from "@/components/layout/RouteViewport.vue";
import { visibleTools, isToolsPath } from "@/router/navigation";

describe("Navigation and motion", () => {
  beforeEach(() => { localStorage.clear(); setActivePinia(createPinia()); });
  it("persists the animation opt-out independently of color preferences", () => {
    const theme = useThemeStore();
    theme.setMotionEnabled(false);
    theme.setPreference("dark");
    expect(document.documentElement.dataset.motion).toBe("off");
    setActivePinia(createPinia());
    expect(useThemeStore().motionEnabled).toBe(false);
    useThemeStore().setMotionEnabled(true);
    expect(document.documentElement.dataset.motion).toBe("system");
  });

  it("retains tool deep links and excludes local tools on remote hosts", () => {
    expect(isToolsPath("/hosts/host-1")).toBe(true);
    expect(isToolsPath("/instances/one/backups")).toBe(false);
    expect(visibleTools(true, true).map(item => item.to)).toEqual(["/hosts", "/updates", "/about"]);
    expect(visibleTools(false, true).some(item => item.to === "/welcome")).toBe(false);
  });

  it("preserves the instance layout when switching tabs and remounts on a different instance", async () => {
    let mounts = 0;
    const Layout = defineComponent({ components: { RouteViewport }, setup() { onMounted(() => mounts++); }, template: '<section><RouteViewport :depth="1" /></section>' });
    const Page = { render: () => h("p", "page") };
    const router = createRouter({ history: createMemoryHistory(), routes: [{ path: "/instances/:id", component: Layout, children: [{ path: "", component: Page }, { path: "terminal", component: Page }] }] });
    await router.push("/instances/one");
    const wrapper = mount(RouteViewport, { global: { plugins: [router, createPinia()] } });
    await flushPromises();
    expect(mounts).toBe(1);
    await router.push("/instances/one/terminal");
    await flushPromises();
    expect(mounts).toBe(1);
    await router.push("/instances/two/terminal");
    await flushPromises();
    expect(mounts).toBe(2);
    wrapper.unmount();
  });
});
