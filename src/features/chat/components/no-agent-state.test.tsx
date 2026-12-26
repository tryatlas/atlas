// @vitest-environment happy-dom
//
// A chat with no agent: what it offers, and how it gets one. If this breaks, a
// fresh install shows a locked composer with nothing to do about it.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => import("@/test/tauri-core"));
vi.mock("@tauri-apps/api/event", () => import("@/test/tauri-event"));

import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import { tauri } from "@/test/tauri-fake";
import type { AgentCatalogEntry } from "@/types/agent-catalog";
import { useAgentRegistryStore } from "@/features/agents/stores/agent-registry-store";
import { useChatStore } from "../stores/chat-store";
import { watchInstalledAgents } from "../lib/removed-agents";
import { NoAgentState } from "./no-agent-state";

const TAB = "tab-1";
const CODEX = {
  id: "codex-acp",
  agentType: "codex-acp",
  name: "Codex",
  source: "npx",
  installed: true,
  enabled: true,
  hiddenModels: [],
  modelOrder: [],
  customModels: [],
} as unknown as AgentCatalogEntry;
const listed = (id: string, name: string, platformSupported = true) => ({
  id,
  name,
  iconDataUrl: null,
  installed: false,
  platformSupported,
});
const agentOf = () => useChatStore.getState().sessions[TAB]?.agentType;

beforeEach(() => {
  localStorage.clear();
  tauri.reset();
  useChatStore.setState({ sessions: {}, activeSessionId: null });
  useAgentRegistryStore.setState({
    hydrated: true,
    registryLoaded: true,
    catalog: [],
    catalogById: {},
    registryEntries: [
      listed("claude-acp", "Claude Code"),
      listed("codex-acp", "Codex"),
      listed("cursor", "Cursor", false),
      listed("obscure-acp", "Obscure"),
    ] as never,
  });
  useChatStore.getState().actions.createSession(TAB);
});
afterEach(cleanup);

describe("an empty chat with no agent", () => {
  it("starts on no agent, and suggests the well-known ones only", () => {
    expect(agentOf()).toBe("none");
    render(<NoAgentState tabId={TAB} />);
    expect(screen.getByRole("button", { name: "Install Claude Code" })).toBeTruthy();
    expect(screen.queryByText("Obscure")).toBeNull();
    // Offered, but not installable here.
    expect(
      (screen.getByRole("button", { name: "Install Cursor" }) as HTMLButtonElement).disabled,
    ).toBe(true);
  });

  it("says nothing until the catalog has answered", () => {
    useAgentRegistryStore.setState({ hydrated: false });
    const { container } = render(<NoAgentState tabId={TAB} />);
    expect(container.innerHTML).toBe("");
  });

  it("installs a suggestion and puts the chat on it", async () => {
    tauri.handleRaw({
      acp_registry_install: () => null,
      acp_registry_list: () => ({ entries: [listed("codex-acp", "Codex")] }),
      agents_catalog: () => ({ entries: [CODEX] }),
    });
    render(<NoAgentState tabId={TAB} />);
    act(() => screen.getByRole("button", { name: "Install Codex" }).click());
    await waitFor(() => expect(agentOf()).toBe("codex-acp"));
    expect(tauri.calls("acp_registry_install")).toHaveLength(1);
  });
});

describe("an agent installed elsewhere", () => {
  it("is given to a chat with none, and to no other", () => {
    useChatStore.getState().actions.createSession("tab-2", "claude-code");
    const stop = watchInstalledAgents();
    useAgentRegistryStore.setState({
      catalog: [CODEX],
      catalogById: { "codex-acp": CODEX },
    });
    stop();
    expect(agentOf()).toBe("codex-acp");
    expect(useChatStore.getState().sessions["tab-2"]?.agentType).toBe("claude-code");
  });
});
