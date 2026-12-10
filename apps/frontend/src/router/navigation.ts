import { Archive, CalendarClock, Stethoscope, Server, ShieldCheck, ArrowUpCircle, Info, Compass } from "lucide-vue-next";

export const toolNavigation = [
  { to: "/backups", labelKey: "nav.backups", icon: Archive, local: true, group: "maintenance" },
  { to: "/schedules", labelKey: "nav.schedules", icon: CalendarClock, local: true, group: "maintenance" },
  { to: "/diagnostics", labelKey: "nav.diagnostics", icon: Stethoscope, local: true, group: "maintenance" },
  { to: "/hosts", labelKey: "nav.hosts", icon: Server, local: false, group: "maintenance" },
  { to: "/users", labelKey: "nav.users", icon: ShieldCheck, local: true, group: "application" },
  { to: "/updates", labelKey: "nav.updates", icon: ArrowUpCircle, local: false, group: "application" },
  { to: "/welcome", labelKey: "nav.welcome", icon: Compass, local: true, group: "application" },
  { to: "/about", labelKey: "nav.about", icon: Info, local: false, group: "application" },
] as const;

export function visibleTools(remote: boolean, readOnly: boolean) {
  return toolNavigation.filter(item => !(remote && item.local) && !(readOnly && item.to === "/welcome"));
}

export function isToolsPath(path: string): boolean {
  return path === "/tools" || toolNavigation.some(item => path === item.to || path.startsWith(`${item.to}/`));
}
