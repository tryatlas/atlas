// @vitest-environment happy-dom
// Activity's "Why did you learn this?": asked of the session that wrote the
// line. The event log names a session by the agent session id it was sent
// on (`agents_send` registers that id for capture), which is the chat tab's
// `acpSessionId`; an open tab with that id is the target, else a new session.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => import("@/test/tauri-core"));
vi.mock("@tauri-apps/api/event", () => import("@/test/tauri-event"));

import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryActivity } from "./memory-activity";
import { useSharedMemoryStore } from "../stores/shared-memory-store";
import { agentUseText } from "../lib/shared-memory-format";
import { tauri } from "@/test/tauri-fake";
import { useAskAgentStore } from "@/features/ask-agent/stores/ask-agent-store";
import { useChatStore } from "@/features/chat/stores/chat-store";
import { useLayoutStore } from "@/features/layout/stores/layout-store";
import type { MemoryEvent } from "../lib/shared-memory-api";

const ACP = "0193f0dd-4444-7000-9000-dddddddddddd";

function event(seq: number, sessionId: string, text: string): MemoryEvent {
  return {
    seq,
    ts: Date.now() - seq * 60_000,
    agent: "claude",
    sessionId,
    kind: "decision",
    key: `k${seq}`,
    payload: { text },
  };
}

beforeEach(() => {
  useLayoutStore.setState(useLayoutStore.getInitialState(), true);
  useLayoutStore.getState().actions.addTab({
    id: "chat-a",
    type: "chat",
    title: "A",
    closable: true,
    dirty: false,
    data: {},
  });
  useChatStore.getState().actions.createSession("chat-a");
  useChatStore.setState((s) => {
    s.sessions["chat-a"].acpSessionId = ACP;
  });
  useSharedMemoryStore.setState({
    projectPath: "/repo",
    loaded: true,
    error: null,
    entries: [],
    events: [event(1, ACP, "Use Postgres"), event(2, "elsewhere", "Keep retries")],
  });
});
afterEach(() => {
  cleanup();
  tauri.reset();
  useAskAgentStore.setState({ request: null });
});

describe("Why did you learn this?", () => {
  it("asks the open session that wrote the line", async () => {
    const user = userEvent.setup();
    render(<MemoryActivity onAsk={() => {}} />);
    await user.click(screen.getByRole("button", { name: /Why did you learn this: decided Use/ }));
    const request = useAskAgentStore.getState().request;
    expect(request?.target).toBe("chat-a");
    expect(request?.prompt).toBe("Why did you learn this? ");
  });

  it("asks a new session, with the provenance, when the writer is not open", async () => {
    const user = userEvent.setup();
    render(<MemoryActivity onAsk={() => {}} />);
    await user.click(screen.getByRole("button", { name: /Why did you learn this: decided Keep/ }));
    const request = useAskAgentStore.getState().request;
    expect(request?.target).toBe("new");
    const provenance = request?.context[request.context.length - 1];
    expect(provenance?.kind === "quote" && provenance.text).toContain("Session: elsewhere");
  });
});

describe("which agents use memory", () => {
  it("names each agent, one that never looked included", async () => {
    tauri.handle({
      memory_agent_use: () => [
        { agent: "codex-acp", sessions: 3, read: 2, saved: 1 },
        { agent: "opencode", sessions: 1, read: 0, saved: 0 },
      ],
    });
    render(<MemoryActivity onAsk={() => {}} />);
    const strip = await screen.findByRole("list", {
      name: "Agents and memory since Atlas started",
    });
    const rows = within(strip).getAllByRole("listitem");
    expect(rows[0].textContent).toContain("read memory in 2 of 3 sessions, saved 1");
    expect(rows[1].textContent).toContain("hasn't read memory, saved nothing");
    expect(tauri.invoke).toHaveBeenCalledWith("memory_agent_use", { projectPath: "/repo" });
  });

  it("shows nothing before an agent has worked here", async () => {
    render(<MemoryActivity onAsk={() => {}} />);
    await waitFor(() =>
      expect(tauri.invoke).toHaveBeenCalledWith("memory_agent_use", { projectPath: "/repo" }),
    );
    expect(screen.queryByRole("list", { name: /Agents and memory/ })).toBeNull();
  });

  it("says a single or complete reading plainly", () => {
    const text = (sessions: number, read: number, saved: number) =>
      agentUseText({ agent: "x", sessions, read, saved });
    expect(text(1, 1, 0)).toBe("read memory, saved nothing");
    expect(text(3, 3, 4)).toBe("read memory in all 3 sessions, saved 4");
  });
});
