// Tabs that show a part of Atlas the signed-in server may not have.
//
// Their entry points are not drawn when it is missing (`server-features.ts`),
// but a tab can be open already: restored with a project, or left from the
// account before. Those are closed, whenever the server or the tabs change.

import { serverHas, type ServerFeature } from "@/features/auth/lib/server-features";
import { useAuthStore } from "@/features/auth/stores/auth-store";
import type { ServerView } from "@/features/auth/lib/auth-api";
import type { TabType } from "@/lib/tab-registry";
import { useLayoutStore } from "../stores/layout-store";

const TAB_FEATURE: Partial<Record<TabType, ServerFeature>> = {
  "team-chat": "chat",
  "comms-draft": "chat",
  agent: "agent",
  "agent-panel": "agent",
  spaces: "spaces",
};

/** Can `type` be opened on `server`? */
export function tabOnServer(type: TabType, server: ServerView | null): boolean {
  const feature = TAB_FEATURE[type];
  return !feature || serverHas(server, feature);
}

function closeTabsOffServer(): void {
  const { server } = useAuthStore.getState();
  if (server?.kind !== "selfHosted") return;
  const { tabs, destination, actions } = useLayoutStore.getState();
  for (const tab of destination ? [...tabs, destination] : tabs) {
    if (!tabOnServer(tab.type, server)) actions.closeTab(tab.id);
  }
}

/** Keep it so, for the life of the app. */
export function watchTabsOffServer(): () => void {
  const offs = [
    useAuthStore.subscribe((s, prev) => {
      if (s.server !== prev.server) closeTabsOffServer();
    }),
    useLayoutStore.subscribe((s, prev) => {
      if (s.tabs !== prev.tabs || s.destination !== prev.destination) closeTabsOffServer();
    }),
  ];
  closeTabsOffServer();
  return () => offs.forEach((off) => off());
}
