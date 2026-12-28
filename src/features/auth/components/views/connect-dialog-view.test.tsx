// @vitest-environment happy-dom
//
// The connect dialog's copy button and its exits.

import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { ConnectDialogView } from "./connect-dialog-view";

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

const CODE = { userCode: "WDJB-MJHT", verificationUri: "https://tryatlas.dev/device" };

function mount(props: Partial<Parameters<typeof ConnectDialogView>[0]> = {}) {
  const handlers = {
    onOpenChange: vi.fn(),
    onCopy: vi.fn(async () => true),
    onRetry: vi.fn(),
    onCancel: vi.fn(),
    onClose: vi.fn(),
    onChoice: vi.fn(),
    onContinue: vi.fn(),
    onOpenSetup: vi.fn(),
  };
  render(
    <ConnectDialogView
      open
      done={false}
      error={null}
      code={CODE}
      starting={false}
      {...handlers}
      {...props}
    />,
  );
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
    mount({ onCopy: vi.fn(async () => false) });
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

  it("Close closes once connected", () => {
    const { onClose } = mount({ done: true });
    expect(screen.getByText("Connected.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(onClose).toHaveBeenCalledOnce();
  });

  it("an error offers Try again", () => {
    const { onRetry } = mount({ error: "The code expired." });
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(onRetry).toHaveBeenCalledOnce();
  });

  it("asks which server, and Continue is what goes on", () => {
    const choice = { kind: "cloud" as const, address: "http://localhost:8000", probe: null };
    const { onChoice, onContinue } = mount({ code: null, choice });
    expect(screen.queryByLabelText("Server address")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Local server" }));
    expect(onChoice).toHaveBeenCalledWith({ kind: "selfHosted" });
    expect(onContinue).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    expect(onContinue).toHaveBeenCalledOnce();
  });

  it("shows the address a server calls itself, to be used by name", () => {
    mount({
      code: null,
      choice: {
        kind: "selfHosted",
        address: "http://127.0.0.1:8000",
        probe: { kind: "elsewhere", url: "http://localhost:8000", message: "Not here." },
      },
    });
    expect(screen.getByText("Not here.")).toBeTruthy();
    expect(screen.getByText("http://localhost:8000")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Use this address" })).toBeTruthy();
  });

  it("opens the setup page of a server nobody has an account on", () => {
    const { onOpenSetup } = mount({
      code: null,
      choice: {
        kind: "selfHosted",
        address: "http://new:8000",
        probe: {
          kind: "needsSetup",
          url: "http://new:8000",
          setupUrl: "http://new:8000/signup",
          message: "No account yet.",
        },
      },
    });
    fireEvent.click(screen.getByRole("button", { name: "Open its setup page" }));
    expect(onOpenSetup).toHaveBeenCalledWith("http://new:8000/signup");
  });

  it("names the server the code is for", () => {
    mount({ serverUrl: "http://localhost:8000" });
    expect(screen.getByText(/Approve this device on http:\/\/localhost:8000/)).toBeTruthy();
  });
});
