import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => import("@/test/tauri-core"));
vi.mock("@tauri-apps/api/event", () => import("@/test/tauri-event"));

import { CLOUD_SERVER, selfHostedServer } from "@/test/servers";
import { useAuthStore } from "@/features/auth/stores/auth-store";
import { AGENT_PANEL_TAB, TEAM_CHAT_TAB, useLayoutStore } from "../stores/layout-store";
import { revealAgentPanel, revealAgentPage } from "./org-agent";
import { SURFACES, surfaceForKey } from "./surfaces";
import { toggleTeamChat, revealTeamChat } from "./team-chat";
import { tabOnServer, watchTabsOffServer } from "./server-tabs";

const types = () => {
  const s = useLayoutStore.getState();
  return [...s.tabs, ...(s.destination ? [s.destination] : [])].map((t) => t.type);
};
let stop: (() => void) | null = null;

beforeEach(() => {
  useLayoutStore.setState(useLayoutStore.getInitialState(), true);
  useAuthStore.setState({ server: CLOUD_SERVER });
});
afterEach(() => stop?.());

describe("tabs of a part the server lacks", () => {
  it("are allowed on Atlas Cloud, signed out, and where the server has it", () => {
    for (const server of [null, CLOUD_SERVER, selfHostedServer({ chat: true })]) {
      expect(tabOnServer("team-chat", server)).toBe(true);
    }
    expect(tabOnServer("team-chat", selfHostedServer())).toBe(false);
    expect(tabOnServer("terminal", selfHostedServer())).toBe(true);
  });

  it("close when the account moves to that server", () => {
    revealAgentPanel();
    revealTeamChat("destination");
    expect(types()).toEqual(expect.arrayContaining(["agent-panel", "team-chat"]));
    stop = watchTabsOffServer();
    useAuthStore.setState({ server: selfHostedServer() });
    expect(types()).not.toContain("agent-panel");
    expect(types()).not.toContain("team-chat");
  });

  it("close when a project brings them back", () => {
    useAuthStore.setState({ server: selfHostedServer() });
    stop = watchTabsOffServer();
    useLayoutStore.getState().actions.addTab(AGENT_PANEL_TAB);
    useLayoutStore.getState().actions.addTab(TEAM_CHAT_TAB);
    expect(types()).not.toContain("agent-panel");
    expect(types()).not.toContain("team-chat");
  });

  it("do not open from a shortcut", () => {
    useAuthStore.setState({ server: selfHostedServer() });
    toggleTeamChat();
    revealAgentPanel();
    revealAgentPage();
    expect(types()).not.toContain("team-chat");
    expect(types()).not.toContain("agent-panel");
    expect(types()).not.toContain("agent");
  });

  it("are not picked by their letter", () => {
    const key = SURFACES.find((s) => s.type === "team-chat")!.key;
    const press = { key, metaKey: false, ctrlKey: false, altKey: false };
    expect(surfaceForKey(press)?.type).toBe("team-chat");
    useAuthStore.setState({ server: selfHostedServer() });
    expect(surfaceForKey(press)).toBeNull();
  });
});
