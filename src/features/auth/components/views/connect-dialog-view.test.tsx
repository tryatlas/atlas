// @vitest-environment happy-dom
//
// The connect dialog's copy button and its exits.

import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { ServerProbe } from "../../lib/auth-api";
import type { ServerChoice } from "../../lib/server-name";
import { ConnectDialogView, type ConnectDialogScreen } from "./connect-dialog-view";

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

const CODE = { userCode: "WDJB-MJHT", verificationUri: "https://tryatlas.dev/device" };

type Props = Parameters<typeof ConnectDialogView>[0];

const waiting: ConnectDialogScreen = { kind: "code", code: CODE, server: null, starting: false };
const choosing = (choice: ServerChoice, recent: string[] = []): ConnectDialogScreen => ({
  kind: "choice",
  choice,
  recent,
  cloudHost: "app.tryatlas.cc",
  checking: false,
});
const checked = (address: string, probe: ServerProbe) =>
  choosing({ kind: "selfHosted", address, probe });

function mount(screen: ConnectDialogScreen = waiting, props: Partial<Props> = {}) {
  const handlers = {
    onOpenChange: vi.fn(),
    onCopy: vi.fn(async () => true),
    onRetry: vi.fn(),
    onCancel: vi.fn(),
    onClose: vi.fn(),
    onChoice: vi.fn(),
    onContinue: vi.fn(),
    onOpenSetup: vi.fn(),
    onBack: vi.fn(),
    onOpenPage: vi.fn(),
    onSwitchOrg: vi.fn(),
  };
  render(<ConnectDialogView open screen={screen} {...handlers} {...props} />);
  return handlers;
}

describe("ConnectDialogView", () => {
  it("says Copied after a copy, then reverts after 2s", async () => {
    vi.useFakeTimers();
    mount();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: /Copy code/ }));
    });
    expect(screen.getByRole("button", { name: /Copied/ })).toBeTruthy();
    act(() => void vi.advanceTimersByTime(2000));
    expect(screen.getByRole("button", { name: /Copy code/ })).toBeTruthy();
  });

  it("keeps Copy code when the copy is refused", async () => {
    mount(waiting, { onCopy: vi.fn(async () => false) });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: /Copy code/ }));
    });
    expect(screen.getByRole("button", { name: /Copy code/ })).toBeTruthy();
  });

  it("Cancel cancels while waiting", () => {
    const { onCancel } = mount();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(onCancel).toHaveBeenCalledOnce();
  });

  it("Done closes once connected", () => {
    const { onClose } = mount({
      kind: "arrival",
      server: null,
      arrival: { name: null, membership: null, offer: null },
    });
    expect(screen.getByText("Connected")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    expect(onClose).toHaveBeenCalledOnce();
  });

  it("an error offers Try again", () => {
    const { onRetry } = mount({ kind: "error", message: "The code expired." });
    expect(screen.getByRole("alert").textContent).toBe("The code expired.");
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(onRetry).toHaveBeenCalledOnce();
  });

  it("asks which server, and Continue is what goes on", () => {
    const choice = { kind: "cloud" as const, address: "http://localhost:8000", probe: null };
    const { onChoice, onContinue } = mount(choosing(choice));
    expect(screen.queryByLabelText("Server address")).toBeNull();
    expect(screen.getByRole("radio", { name: /Atlas Cloud/ }).getAttribute("aria-checked")).toBe(
      "true",
    );
    fireEvent.click(screen.getByRole("radio", { name: /Local server/ }));
    expect(onChoice).toHaveBeenCalledWith({ kind: "selfHosted" });
    expect(onContinue).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    expect(onContinue).toHaveBeenCalledOnce();
  });

  it("fills the field with an address used before, and contacts nothing", () => {
    const { onChoice, onContinue } = mount(
      choosing({ kind: "selfHosted", address: "", probe: null }, [
        "http://192.168.0.229:8000",
        "http://localhost:8000",
      ]),
    );
    fireEvent.click(screen.getByRole("button", { name: "192.168.0.229:8000" }));
    expect(onChoice).toHaveBeenCalledWith({ address: "http://192.168.0.229:8000" });
    expect(onContinue).not.toHaveBeenCalled();
  });

  it("shows the address a server calls itself, to be used by name", () => {
    const message = "This server calls itself http://localhost:8000.";
    mount(
      checked("http://127.0.0.1:8000", {
        kind: "elsewhere",
        url: "http://localhost:8000",
        message,
      }),
    );
    expect(screen.getByText(message)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Use this address" })).toBeTruthy();
  });

  it("says why an address was refused, and offers to try it again", () => {
    const { onContinue } = mount(
      checked("http://192.168.0.50:8000", { kind: "refused", message: "Nothing answers there." }),
    );
    expect(screen.getByRole("alert").textContent).toBe("Nothing answers there.");
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(onContinue).toHaveBeenCalledOnce();
  });

  it("shows what an unencrypted server has, warns, and asks to go on", () => {
    const { onContinue, onBack } = mount({
      kind: "unencrypted",
      server: {
        kind: "unencrypted",
        url: "http://192.168.0.229:8000",
        edition: "community",
        features: { sync: true, chat: false, teleport: true },
        message: "Anyone could read it.",
      },
    });
    expect(screen.getByText("192.168.0.229:8000")).toBeTruthy();
    expect(screen.getByText("community")).toBeTruthy();
    expect(screen.getByText("timeline sync")).toBeTruthy();
    // What it leaves out, and nothing this build has no name for.
    expect(screen.getByText(/team chat, calls/)).toBeTruthy();
    expect(screen.queryByText(/teleport/)).toBeNull();
    expect(screen.getByRole("alert").textContent).toBe(
      "This connection is not encryptedAnyone could read it.",
    );
    expect(screen.queryByRole("button", { name: "Continue" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Sign in anyway" }));
    expect(onContinue).toHaveBeenCalledOnce();
    // Back is another look at the address, not a sign-in.
    fireEvent.click(screen.getByRole("button", { name: "Back" }));
    expect(onBack).toHaveBeenCalledOnce();
  });

  it("opens the setup page of a server nobody has an account on", () => {
    const { onOpenSetup } = mount(
      checked("http://new:8000", {
        kind: "needsSetup",
        url: "http://new:8000",
        setupUrl: "http://new:8000/setup",
        message: "No account yet.",
      }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Open its setup page" }));
    expect(onOpenSetup).toHaveBeenCalledWith("http://new:8000/setup");
  });

  it("names the server the code is for, by its host", () => {
    mount({ ...waiting, server: "http://localhost:8000" } as ConnectDialogScreen);
    expect(screen.getByText("Approve this device on localhost:8000")).toBeTruthy();
  });

  it("goes back from the code, and opens its page again", () => {
    const { onBack, onOpenPage } = mount();
    fireEvent.click(screen.getByRole("button", { name: "Open page again" }));
    expect(onOpenPage).toHaveBeenCalledOnce();
    fireEvent.click(screen.getByRole("button", { name: "Back" }));
    expect(onBack).toHaveBeenCalledOnce();
  });

  it("offers the account's organisation when the one on screen is local", () => {
    const { onSwitchOrg, onClose } = mount({
      kind: "arrival",
      server: "http://192.168.0.229:8000",
      arrival: {
        name: "Ukay Khing",
        membership: "Admin of dev",
        offer: { from: "Personal", to: "dev" },
      },
    });
    expect(screen.getByText("on 192.168.0.229:8000")).toBeTruthy();
    expect(screen.getByText("Admin of dev")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Switch to dev" }));
    expect(onSwitchOrg).toHaveBeenCalledOnce();
    fireEvent.click(screen.getByRole("button", { name: "Stay in Personal" }));
    expect(onClose).toHaveBeenCalledOnce();
  });
});
