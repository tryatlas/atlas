import { describe, expect, it } from "vitest";
import {
  NO_AGENT_ID,
  RETIRED_AGENT_ID,
  agentTypeFromPluginId,
  hasNoAgent,
  pluginIdForAgent,
} from "./agent";

describe("pluginIdForAgent", () => {
  it("names no agent for a session with no agent type, or the retired `custom`", () => {
    // Naming any would aim at one the user may never have installed
    // (ADR-0002), and `switchableAgentOf` resolves the same inputs the same
    // way: the two must not disagree about one session.
    expect(pluginIdForAgent(undefined)).toBe(NO_AGENT_ID);
    expect(pluginIdForAgent("custom")).toBe(NO_AGENT_ID);
  });

  it("maps a first-party agent type to its spec id", () => {
    expect(pluginIdForAgent("claude-code")).toBe("claude-code-ts");
    expect(pluginIdForAgent("codex")).toBe("codex");
  });

  it("passes an external agent's id through — its type IS its plugin id", () => {
    expect(pluginIdForAgent("amp-acp")).toBe("amp-acp");
  });
});

describe("hasNoAgent", () => {
  it("is a tab nothing could ever run: none chosen, or the retired built-in agent", () => {
    expect(hasNoAgent(NO_AGENT_ID)).toBe(true);
    expect(hasNoAgent(RETIRED_AGENT_ID)).toBe(true);
    // An uninstalled agent comes back when it is reinstalled.
    expect(hasNoAgent("claude-code")).toBe(false);
    expect(hasNoAgent(undefined)).toBe(false);
  });
});

describe("agentTypeFromPluginId", () => {
  it("round-trips an external claude-family agent instead of collapsing it", () => {
    // The registry agent "claude-acp" is EXTERNAL: its identity is its plugin
    // id, and every seed gate compares `agentTypeFromPluginId(snap.plugin_id)`
    // against the tab's stored type ("claude-acp"). The old
    // `startsWith("claude")` collapse returned "claude-code" here, so the
    // gates saw a mismatch on every legitimate snapshot and dropped the
    // modes/knobs seeds — the Options pill died for a live session.
    expect(agentTypeFromPluginId("claude-acp")).toBe("claude-acp");
    expect(agentTypeFromPluginId(pluginIdForAgent("claude-acp"))).toBe("claude-acp");
  });

  it("still maps the native claude plugin ids to claude-code", () => {
    expect(agentTypeFromPluginId("claude-code-ts")).toBe("claude-code");
    expect(agentTypeFromPluginId("claude-code")).toBe("claude-code");
  });

  it("first-party and unknown ids behave as before", () => {
    expect(agentTypeFromPluginId("codex")).toBe("codex");
    expect(agentTypeFromPluginId("amp-acp")).toBe("amp-acp");
  });
});
