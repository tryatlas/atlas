import { beforeEach, describe, expect, it, vi } from "vitest";

const settings = { defaultAgent: "" };
const globals = { newSessionUsesLastAgent: true };
let lastPicked: string | null = null;
const catalogById: Record<string, { agentType: string; installed: boolean; enabled: boolean }> = {};

vi.mock("@/features/app/stores/app-store", () => ({
  useAppStore: { getState: () => ({ currentProject: { path: "/work/app" } }) },
}));
vi.mock("@/features/agents/stores/agent-registry-store", () => ({
  useAgentRegistryStore: { getState: () => ({ catalogById }) },
}));
vi.mock("@/features/agents/lib/agent-meta", () => ({
  switchableAgentIds: () =>
    Object.values(catalogById)
      .filter((e) => e.installed && e.enabled)
      .map((e) => e.agentType)
      .sort(),
}));
vi.mock("@/features/settings/lib/use-scoped-setting", () => ({
  projectSettingNow: (_path: string, key: "defaultAgent") => settings[key],
}));

vi.mock("@/features/settings/stores/settings-store", () => ({
  useSettingsStore: { getState: () => ({ settings: globals }) },
}));
vi.mock("./last-agent-pref", () => ({ loadLastAgentPref: () => lastPicked }));

const { agentForNewSession, defaultAgentForNewSession } = await import("./default-agent");

beforeEach(() => {
  settings.defaultAgent = "";
  globals.newSessionUsesLastAgent = true;
  lastPicked = null;
  for (const key of Object.keys(catalogById)) delete catalogById[key];
});

describe("defaultAgentForNewSession", () => {
  it("is no agent when none is installed, or the catalog has not loaded", () => {
    expect(defaultAgentForNewSession()).toBe("none");
  });

  it("is the first installed agent when none is chosen", () => {
    catalogById.codex = { agentType: "codex", installed: true, enabled: true };
    catalogById["claude-code"] = { agentType: "claude-code", installed: true, enabled: true };
    expect(defaultAgentForNewSession()).toBe("claude-code");
  });

  it("is the chosen agent once it is installed", () => {
    settings.defaultAgent = "claude-code";
    catalogById["claude-code"] = { agentType: "claude-code", installed: true, enabled: true };
    expect(defaultAgentForNewSession()).toBe("claude-code");
  });

  it("falls back to an installed agent for a choice that cannot start", () => {
    catalogById.codex = { agentType: "codex", installed: true, enabled: true };
    // The default before ADR-0032, still in settings files.
    settings.defaultAgent = "atlas-agent";
    expect(defaultAgentForNewSession()).toBe("codex");
    settings.defaultAgent = "claude-code";
    catalogById["claude-code"] = { agentType: "claude-code", installed: true, enabled: false };
    expect(defaultAgentForNewSession()).toBe("codex");
  });
});

describe("agentForNewSession", () => {
  it("is the agent last picked, while it is installed", () => {
    catalogById.codex = { agentType: "codex", installed: true, enabled: true };
    lastPicked = "codex";
    expect(agentForNewSession()).toBe("codex");
    catalogById.codex.installed = false;
    expect(agentForNewSession()).toBe("none");
  });

  it("is the default agent when the setting is off or nothing was picked", () => {
    settings.defaultAgent = "claude-code";
    catalogById["claude-code"] = { agentType: "claude-code", installed: true, enabled: true };
    catalogById.codex = { agentType: "codex", installed: true, enabled: true };
    expect(agentForNewSession()).toBe("claude-code");
    lastPicked = "codex";
    globals.newSessionUsesLastAgent = false;
    expect(agentForNewSession()).toBe("claude-code");
  });
});
