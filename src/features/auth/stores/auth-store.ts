// Account state, mirrored from Rust.
//
// This store is a pure reflection of `atlas:auth-changed`. It never decides
// anything: Rust owns the credential, the grant, and every transition, so the
// only writer here is the event handler wired up once in App.tsx.
//
// `dialogOpen` is the one piece of genuinely local state — whether the connect
// dialog is on screen. It is separate from `status` because a user can dismiss
// the dialog while a grant is still valid, and reopening it must resume rather
// than restart.

import { create } from "zustand";
import {
  auth,
  type AccountEntry,
  type AuthSnapshot,
  type ServerView,
  type SignInTarget,
} from "../lib/auth-api";
import type { ServerChoice } from "../lib/server-name";
import {
  identify as identifyTelemetry,
  resetIdentity as resetTelemetryIdentity,
} from "@/features/telemetry/posthog-client";

/**
 * Keep the renderer's crash-reporting identity in step with the account.
 *
 * Rust does the same for product events off its own auth funnel; posthog-js
 * holds a separate distinct id in localStorage, so it has to be told here. Done
 * inside `setSnapshot` because that is the store's single write path — every
 * transition, including the launch restore, passes through it exactly once.
 *
 * `connecting`, and `signed-in` before the profile lands, are deliberately left
 * alone: the next snapshot carries the user, and resetting in that gap would
 * bounce attribution back to the device for no reason.
 */
function syncTelemetryIdentity(snapshot: AuthSnapshot): void {
  // An account on somebody's own server is not Atlas's to know about: crashes
  // are filed under the device, as they are signed out.
  const selfHosted = snapshot.status === "signed-in" && snapshot.server?.kind === "selfHosted";
  if (snapshot.status === "signed-out" || selfHosted) {
    resetTelemetryIdentity();
    return;
  }
  if (snapshot.status === "signed-in" && snapshot.user) {
    identifyTelemetry({
      distinctId: snapshot.user.id,
      email: snapshot.user.email,
      name: snapshot.user.name,
      orgId: snapshot.activeOrgId ?? null,
    });
  }
}

interface AuthStoreState {
  snapshot: AuthSnapshot;
  /** The server of the account in use; `null` signed out. Kept while another
   *  is being signed in to: until that lands, this one is still in use, and
   *  the window must not redraw itself for a server nobody has approved. */
  server: ServerView | null;
  /** Every account this device is signed in to, the one in use included. */
  accounts: AccountEntry[];
  /** The self-hosted addresses signed in at, newest first. */
  recentServers: string[];
  /** A sign-in landed with the dialog open, which now says so. */
  arrived: boolean;
  /** The grant is being abandoned for another choice: the account in use being
   *  reported again meanwhile is not a sign-in landing. */
  backingOut: boolean;
  /** The choice of server, from the dialog opening until a sign-in lands or is
   *  abandoned: a failed one goes back to it as it was. */
  choice: ServerChoice | null;
  /** Whether the connect dialog is showing. */
  dialogOpen: boolean;
  /** Last grant failure, shown inside the dialog. Cleared on the next attempt. */
  error: string | null;
  /** True between clicking the button and Rust confirming the grant started. */
  starting: boolean;
  actions: {
    setSnapshot: (snapshot: AuthSnapshot) => void;
    setError: (message: string) => void;
    /** Re-read `accounts` and `recentServers`. */
    refreshAccounts: () => Promise<void>;
    /** Show the dialog: the running grant's code, or the choice of server. A
     *  sign-in always starts from the choice. */
    beginSignIn: () => Promise<void>;
    setChoice: (choice: Partial<Pick<ServerChoice, "kind" | "address">>) => void;
    /** Continue: check the address if there is one, then ask for a code. */
    submitChoice: () => Promise<void>;
    /** Back from a failure to the choice, as it was. */
    chooseAgain: () => void;
    /** Back to the choice, from the check of a server or from the code. A
     *  running grant is abandoned; the dialog stays. */
    backToChoice: () => Promise<void>;
    /** Dismiss the dialog and abandon the grant. */
    cancelSignIn: () => Promise<void>;
    /** Dismiss the dialog, leaving the grant running. */
    closeDialog: () => void;
    /**
     * Sign out. Resolves to whether the server session was revoked too —
     * `false` means this device is signed out but the server session may
     * outlive it. The signed-out state itself arrives as an event, not from
     * this promise.
     */
    signOut: () => Promise<boolean>;
    /** Pull the current state from Rust (mount hydration). */
    hydrate: () => Promise<void>;
  };
}

let signInGeneration = 0;
let snapshotGeneration = 0;

/** Where a self-hosted server answers on the computer that runs it. */
export const DEFAULT_ADDRESS = "http://localhost:8000";

const freshChoice = (): ServerChoice => ({
  kind: "cloud",
  address: DEFAULT_ADDRESS,
  probe: null,
});

function snapshotServer(snapshot: AuthSnapshot): ServerView | null {
  return snapshot.status === "signed-in" ? snapshot.server : null;
}

function sameServer(a: ServerView | null, b: ServerView | undefined): boolean {
  return !!a && !!b && JSON.stringify(a) === JSON.stringify(b);
}

/** Ask for a code from `target` and show it. */
async function start(target: SignInTarget): Promise<void> {
  const { getState: get, setState: set } = useAuthStoreBase;
  const generation = ++signInGeneration;
  const snapshotVersion = snapshotGeneration;
  set({ error: null, starting: true });
  try {
    const snapshot = await auth.signIn(target);
    if (generation !== signInGeneration) return;
    if (snapshotVersion === snapshotGeneration) get().actions.setSnapshot(snapshot);
    set({ starting: false });
  } catch (e) {
    if (generation !== signInGeneration) return;
    set({ error: e instanceof Error ? e.message : String(e), starting: false });
  }
}

const useAuthStoreBase = create<AuthStoreState>()((set, get) => ({
  snapshot: { status: "signed-out" },
  server: null,
  accounts: [],
  recentServers: [],
  arrived: false,
  backingOut: false,
  choice: null,
  dialogOpen: false,
  error: null,
  starting: false,

  actions: {
    setSnapshot: (snapshot) => {
      snapshotGeneration++;
      syncTelemetryIdentity(snapshot);
      set((s) => {
        // A sign-in finished, rather than the account in use being reported
        // again: by a refresh behind the dialog, or because another account's
        // sign-in failed (its error is here already).
        // One that beat the cancel to it is a sign-in all the same: it is on
        // a server that was not in use.
        const sameAccount = !!s.server && s.server.url === snapshotServer(snapshot)?.url;
        const landed =
          snapshot.status === "signed-in" &&
          !s.error &&
          (!sameAccount || (s.snapshot.status !== "signed-in" && !s.backingOut));
        return {
          snapshot,
          server:
            snapshot.status === "signed-in"
              ? // The same server is the same value: what draws by it redraws
                // only when something about it changed.
                sameServer(s.server, snapshot.server)
                ? s.server
                : (snapshot.server ?? null)
              : snapshot.status === "signed-out"
                ? null
                : s.server,
          choice: landed ? null : s.choice,
          starting: landed || snapshot.status !== "signed-in" ? false : s.starting,
          // The dialog says so, and offers where to go next. Whoever draws it
          // closes it when there is nothing to offer.
          arrived: landed ? s.dialogOpen : s.arrived && snapshot.status === "signed-in",
        };
      });
    },

    setError: (message) => set({ error: message, starting: false }),

    refreshAccounts: async () => {
      try {
        const { accounts, recentServers } = await auth.accounts();
        set({ accounts, recentServers });
      } catch {
        // What is listed already is as good as we know.
      }
    },

    beginSignIn: async () => {
      const { snapshot } = get();
      // A grant is running: the same call resumes it and reopens its page.
      if (snapshot.status === "connecting") {
        set({ dialogOpen: true });
        await start(
          snapshot.server.url
            ? { kind: "selfHosted", url: snapshot.server.url }
            : { kind: "cloud" },
        );
        return;
      }
      const generation = ++signInGeneration;
      set({
        dialogOpen: true,
        error: null,
        starting: false,
        arrived: false,
        choice: freshChoice(),
      });
      await get().actions.refreshAccounts();
      const lastServer = get().recentServers[0];
      if (generation !== signInGeneration || !lastServer) return;
      // Only the field, and only if nobody has typed in it: which server is
      // still theirs to choose.
      set((s) =>
        s.choice && s.choice.address === DEFAULT_ADDRESS
          ? { choice: { ...s.choice, address: lastServer } }
          : {},
      );
    },

    setChoice: (change) => {
      // An answer still on its way is about the address before this one.
      signInGeneration++;
      set((s) =>
        s.choice ? { choice: { ...s.choice, ...change, probe: null }, starting: false } : {},
      );
    },

    submitChoice: async () => {
      const { choice, starting } = get();
      if (!choice || starting) return;
      if (choice.kind === "cloud") {
        await start({ kind: "cloud" });
        return;
      }
      // They have read that the connection is not encrypted, and went on.
      if (choice.probe?.kind === "unencrypted") {
        await start({ kind: "selfHosted", url: choice.probe.url });
        return;
      }
      // "This server calls itself …": pressing Continue on that is choosing it.
      const address = choice.probe?.kind === "elsewhere" ? choice.probe.url : choice.address;
      const generation = ++signInGeneration;
      set({ choice: { ...choice, address, probe: null }, starting: true });
      try {
        const probe = await auth.probeServer(address);
        if (generation !== signInGeneration) return;
        if (probe.kind === "ready") {
          await start({ kind: "selfHosted", url: probe.url });
          return;
        }
        set((s) => ({ starting: false, choice: s.choice && { ...s.choice, probe } }));
      } catch (e) {
        if (generation !== signInGeneration) return;
        set((s) => ({
          starting: false,
          choice: s.choice && {
            ...s.choice,
            probe: { kind: "refused", message: e instanceof Error ? e.message : String(e) },
          },
        }));
      }
    },

    chooseAgain: () =>
      set((s) => ({ error: null, starting: false, choice: s.choice ?? freshChoice() })),

    backToChoice: async () => {
      const generation = ++signInGeneration;
      const running = get().snapshot.status === "connecting";
      set((s) => ({
        error: null,
        starting: false,
        backingOut: running,
        choice: { ...(s.choice ?? freshChoice()), probe: null },
      }));
      if (!running) return;
      try {
        const snapshot = await auth.cancelSignIn();
        if (generation === signInGeneration) get().actions.setSnapshot(snapshot);
      } catch {
        // The choice is on screen either way; the next Continue starts afresh.
      } finally {
        set({ backingOut: false });
      }
    },

    cancelSignIn: async () => {
      const generation = ++signInGeneration;
      set({ dialogOpen: false, error: null, starting: false, arrived: false, choice: null });
      try {
        const snapshot = await auth.cancelSignIn();
        if (generation === signInGeneration) get().actions.setSnapshot(snapshot);
      } catch {
        // Cancelling is best-effort; the dialog is already gone either way.
      }
    },

    closeDialog: () => set({ dialogOpen: false, arrived: false }),

    signOut: async () => {
      try {
        return await auth.signOut();
      } catch {
        // The local half cannot fail — Rust clears before it can return an
        // error at all — so an IPC failure here says nothing about the server
        // session, and the caveat is the honest thing to show.
        return false;
      }
    },

    hydrate: async () => {
      const generation = snapshotGeneration;
      try {
        const snapshot = await auth.snapshot();
        // Never resurrect the dialog from hydration — if a grant is still in
        // flight it belongs in the title bar, not popped over the project.
        if (generation === snapshotGeneration) get().actions.setSnapshot(snapshot);
      } catch {
        // A failed hydrate leaves the default signed-out state, which is the
        // correct thing to show when we cannot tell.
      }
      void get();
    },
  },
}));

export const useAuthStore = useAuthStoreBase;
