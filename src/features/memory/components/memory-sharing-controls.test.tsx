// @vitest-environment happy-dom
// The Memory panel's sharing popover: the "sessions outside Atlas" switch is
// off by default, persists through its own command, and is inert while Shared
// is off (nothing is extracted then, so it would promise nothing).
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemorySharingControls } from "./memory-sharing-controls";
import { useMemorySharingStore } from "../stores/memory-sharing-store";
import { useSettingsNav } from "@/features/settings/stores/settings-nav-store";
import { useByokStore } from "@/features/settings/stores/byok-store";
import {
  EXTERNAL_SESSIONS_LABEL,
  EXTERNAL_SESSIONS_NEEDS_SHARING,
  NEEDS_PROVIDER_KEY,
} from "../lib/memory-sharing-copy";

const PROJECT = "/work/acme";

function backend({ sharing, external }: { sharing: boolean; external: boolean }) {
  invoke.mockImplementation(async (cmd: string) => {
    switch (cmd) {
      case "memory_sharing_get":
        return sharing;
      case "memory_from_external_sessions_get":
        return external;
      case "memory_summarizer_get":
        return { mode: "raw", provider: "", model: "" };
      case "byok_list":
        return {};
      default:
        return null;
    }
  });
}

async function openPopover() {
  render(<MemorySharingControls projectPath={PROJECT} />);
  await waitFor(() => expect(useMemorySharingStore.getState().loaded).toBe(true));
  await userEvent.click(screen.getByLabelText("Memory sharing settings"));
  return screen.findByRole("switch", { name: EXTERNAL_SESSIONS_LABEL });
}

beforeEach(() => {
  invoke.mockReset();
  useMemorySharingStore.setState({
    projectPath: null,
    enabled: true,
    fromExternalSessions: false,
    paused: null,
    loaded: false,
  });
  useByokStore.setState({ loaded: false, keys: {} });
});
afterEach(cleanup);

describe("the handoff mode row", () => {
  it("is one Tab stop, and the arrows choose among the modes that can be chosen", async () => {
    backend({ sharing: true, external: false });
    useByokStore.setState({
      loaded: true,
      keys: { anthropic: { provider: "anthropic" } as never },
    });
    await openPopover();
    const group = screen.getByRole("radiogroup", { name: "Handoff summarizer" });
    const raw = within(group).getByRole("radio", { name: /Raw/ });
    const provider = within(group).getByRole("radio", { name: /Provider/ });
    expect(raw.getAttribute("aria-checked")).toBe("true");
    expect([raw.tabIndex, provider.tabIndex]).toEqual([0, -1]);

    raw.focus();
    await userEvent.keyboard("{ArrowRight}");
    expect(useMemorySharingStore.getState().pref.mode).toBe("provider");
    expect(document.activeElement).toBe(provider);
    await userEvent.keyboard("{ArrowRight}");
    expect(useMemorySharingStore.getState().pref.mode).toBe("raw");
    expect(document.activeElement).toBe(raw);
  });
});

describe("choosing a provider", () => {
  it("says a key is missing and where to add one, not that it is coming soon", async () => {
    backend({ sharing: true, external: false });
    await openPopover();
    expect(await screen.findByText(NEEDS_PROVIDER_KEY)).toBeTruthy();
    const provider = screen.getByRole("radio", { name: /Provider/ });
    expect(provider.getAttribute("title")).not.toMatch(/coming soon/);

    await userEvent.click(screen.getByRole("button", { name: "Add a provider key" }));
    expect(useSettingsNav.getState().open).toBe(true);
    expect(useSettingsNav.getState().section).toBe("agents");
  });

  it("says why nothing is learned while the provider refuses", async () => {
    backend({ sharing: true, external: false });
    const answer = invoke.getMockImplementation()!;
    invoke.mockImplementation(async (cmd: string) =>
      cmd === "memory_extraction_paused"
        ? { provider: "openai", model: "gpt-4o", error: "401 invalid key", retryInSecs: 100 }
        : answer(cmd),
    );
    await openPopover();
    const note = await screen.findByText(/Extraction is on hold/);
    expect(note.textContent).toMatch(/401 invalid key/);
    expect(note.textContent).toMatch(/in 2 min/);
  });
});

describe("the sessions-outside-Atlas switch", () => {
  it("is off by default and turning it on persists for the project", async () => {
    backend({ sharing: true, external: false });
    const toggle = await openPopover();
    expect(toggle.getAttribute("aria-checked")).toBe("false");
    expect(toggle.getAttribute("aria-disabled")).not.toBe("true");

    await userEvent.click(toggle);
    expect(invoke).toHaveBeenCalledWith("memory_from_external_sessions_set", {
      projectPath: PROJECT,
      enabled: true,
    });
    expect(toggle.getAttribute("aria-checked")).toBe("true");
  });

  it("shows the stored choice but is disabled while Shared is off", async () => {
    backend({ sharing: false, external: true });
    const toggle = await openPopover();
    expect(toggle.getAttribute("aria-checked")).toBe("true");
    expect(toggle.getAttribute("aria-disabled")).toBe("true");
    expect(screen.getByText(EXTERNAL_SESSIONS_NEEDS_SHARING)).toBeTruthy();

    await userEvent.click(toggle);
    expect(invoke).not.toHaveBeenCalledWith("memory_from_external_sessions_set", expect.anything());
  });
});
