import { useEffect } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { toast } from "sonner";

import { switchOrg } from "@/features/organisations/lib/org-switch";
import { useOrgStore } from "@/features/organisations/stores/org-store";
import { serverUrlOf } from "@/features/organisations/types";
import { ROLE_LABELS } from "../lib/roles";
import { CLOUD_WEB_HOST } from "../lib/server-features";
import { useAuthStore } from "../stores/auth-store";
import { ConnectDialogView, type ConnectDialogScreen } from "./views/connect-dialog-view";

/** The connecting dialog's container (see `ConnectDialogView` for why the
 *  device code is the content). Mounted once, in `App.tsx`. */
export function ConnectDialog() {
  const open = useAuthStore((s) => s.dialogOpen);
  const snapshot = useAuthStore((s) => s.snapshot);
  const error = useAuthStore((s) => s.error);
  const starting = useAuthStore((s) => s.starting);
  const choice = useAuthStore((s) => s.choice);
  const recent = useAuthStore((s) => s.recentServers);
  const arrived = useAuthStore((s) => s.arrived);
  const {
    beginSignIn,
    backToChoice,
    cancelSignIn,
    closeDialog,
    setChoice,
    submitChoice,
    chooseAgain,
  } = useAuthStore((s) => s.actions);
  const organisations = useOrgStore((s) => s.organisations);
  const activeOrganisationId = useOrgStore((s) => s.activeOrganisationId);

  const connecting = snapshot.status === "connecting" ? snapshot : null;
  const signedIn = snapshot.status === "signed-in" ? snapshot : null;
  const done = !!signedIn && !choice;

  // The organisation of this account to go to. Only from one kept on this
  // computer: one that is on another server has been moved from already
  // (`followAccount`), and one on this server is where they are.
  const active = organisations.find((o) => o.id === activeOrganisationId);
  const theirs = signedIn?.orgs?.find((o) => o.id === signedIn.activeOrgId) ?? signedIn?.orgs?.[0];
  const movable = done && !!theirs && !!active && !active.remoteId;
  // Listed in this window a moment after the sign-in lands, and only then
  // somewhere to go.
  const target =
    movable && signedIn
      ? organisations.find(
          (o) => o.remoteId === theirs.id && serverUrlOf(o) === signedIn.server.url,
        )
      : undefined;

  // Nothing to offer: signing in is the end of it, as it always was. While the
  // account's organisations are not known yet (`null`), wait for them.
  const nothingToOffer = open && arrived && done && signedIn?.orgs != null && !movable;
  useEffect(() => {
    if (nothingToOffer) closeDialog();
  }, [nothingToOffer, closeDialog]);

  const screen = ((): ConnectDialogScreen => {
    if (signedIn && done) {
      return {
        kind: "arrival",
        server: signedIn.server.url,
        arrival: {
          name: signedIn.user?.name ?? null,
          membership: theirs
            ? `${theirs.role ? ROLE_LABELS[theirs.role] : "Member"} of ${theirs.name}`
            : null,
          offer: target && active ? { from: active.name, to: target.name } : null,
        },
      };
    }
    if (error) return { kind: "error", message: error };
    if (connecting || !choice) {
      return { kind: "code", code: connecting, server: connecting?.server.url ?? null, starting };
    }
    if (choice.kind === "selfHosted" && choice.probe?.kind === "unencrypted") {
      return { kind: "unencrypted", server: choice.probe };
    }
    return { kind: "choice", choice, recent, cloudHost: CLOUD_WEB_HOST, checking: starting };
  })();

  return (
    <ConnectDialogView
      open={open}
      onOpenChange={(next) => {
        // Closing the dialog abandons the attempt. Leaving a poll loop running
        // against a request the user visibly cancelled would be dishonest.
        // Once signed in there is nothing to abandon.
        if (next) return;
        if (done) closeDialog();
        else void cancelSignIn();
      }}
      screen={screen}
      onChoice={setChoice}
      onContinue={() => void submitChoice()}
      onOpenSetup={(url) =>
        void openUrl(url).catch(() => toast.error("Could not open your browser."))
      }
      onBack={() => void backToChoice()}
      // The same call resumes the grant and opens its page again.
      onOpenPage={() => void beginSignIn()}
      onSwitchOrg={() => {
        closeDialog();
        // Asks about running agents and unsaved files before it moves.
        if (target) void switchOrg(target.id);
      }}
      onCopy={async () => {
        if (!connecting) return false;
        try {
          await navigator.clipboard.writeText(connecting.userCode);
          return true;
        } catch {
          // Clipboard access can be refused. The code is on screen and
          // selectable, so the fallback is the user reading it — no error
          // worth raising.
          return false;
        }
      }}
      onRetry={chooseAgain}
      onCancel={() => void cancelSignIn()}
      onClose={closeDialog}
    />
  );
}
