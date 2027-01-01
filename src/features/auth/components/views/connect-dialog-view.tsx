import { Button, Callout, Dialog, DialogContent } from "@tryatlas/design";
import type { ServerChoice, UnencryptedServer } from "../../lib/server-name";
import { ConnectArrival, type Arrival } from "./connect-arrival";
import { ConnectChoice, type ChoiceChange } from "./connect-choice";
import { ConnectCode, type DeviceCode } from "./connect-code";
import { ConnectScreen } from "./connect-screen";
import { ConnectServerCheck } from "./connect-server-check";

/** What the dialog is showing: one of these at a time. Its `server` is an
 *  address, or `null` for Atlas Cloud. */
export type ConnectDialogScreen =
  /** Which server, while that is still the question. `recent` is the
   *  self-hosted addresses signed in at before, newest first. */
  | {
      kind: "choice";
      choice: ServerChoice;
      recent: readonly string[];
      /** Where Atlas Cloud's web app is, to say under its option. */
      cloudHost: string;
      checking: boolean;
    }
  | { kind: "unencrypted"; server: UnencryptedServer }
  | { kind: "code"; code: DeviceCode | null; server: string | null; starting: boolean }
  | { kind: "error"; message: string }
  | { kind: "arrival"; arrival: Arrival; server: string | null };

/**
 * The connecting dialog.
 *
 * **The device code is the content.** It used to sit behind a "Trouble?"
 * disclosure, on the reasoning that the URL Atlas opened already carried the
 * code so nobody needed to read it. That reasoning was sound and the conclusion
 * was wrong: a link that carries the code is exactly what lets someone else's
 * grant be approved by a signed-in user who clicked a link. Atlas now opens the
 * *plain* approval page, so this code is the only way the browser can learn
 * which grant to approve — and the user reading it across is what guarantees
 * the approved grant is this one.
 *
 * Before it, the choice of server: Atlas Cloud, or one somebody runs
 * themselves, by its address. It is asked every time and nothing is contacted
 * until Continue; an address used before is filled in, not used.
 * A server reached over plain http is shown with what it has and a warning,
 * and is signed in to only from there.
 *
 * After it, who signed in. When the organisation on screen is kept on this
 * computer and the account has one of its own, the dialog offers the move:
 * nothing in a local organisation syncs, and nothing else says so.
 *
 * So: the code up front, one button that copies it and says so, and the waiting
 * state underneath. No corner close: Escape, a click outside and the footer
 * button are the ways out, and all of them abandon the grant.
 */
export function ConnectDialogView({
  open,
  onOpenChange,
  screen,
  onChoice,
  onContinue,
  onOpenSetup,
  onBack,
  onCopy,
  onOpenPage,
  onSwitchOrg,
  onRetry,
  onCancel,
  onClose,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  screen: ConnectDialogScreen;
  onChoice: (change: ChoiceChange) => void;
  onContinue: () => void;
  onOpenSetup: (url: string) => void;
  /** Back to the choice of server. */
  onBack: () => void;
  /** Copies the code; resolves whether it landed. */
  onCopy: () => Promise<boolean>;
  /** Open the approval page again. */
  onOpenPage: () => void;
  /** Take the organisation on offer. */
  onSwitchOrg: () => void;
  onRetry: () => void;
  onCancel: () => void;
  onClose: () => void;
}) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent showCloseButton={false} data-connect-dialog="" className="gap-0 p-0">
        {screen.kind === "choice" ? (
          <ConnectChoice
            choice={screen.choice}
            recent={screen.recent}
            cloudHost={screen.cloudHost}
            checking={screen.checking}
            onChoice={onChoice}
            onContinue={onContinue}
            onOpenSetup={onOpenSetup}
            onCancel={onCancel}
          />
        ) : screen.kind === "unencrypted" ? (
          <ConnectServerCheck
            server={screen.server}
            onContinue={onContinue}
            onBack={onBack}
            onCancel={onCancel}
          />
        ) : screen.kind === "code" ? (
          <ConnectCode
            code={screen.code}
            server={screen.server}
            starting={screen.starting}
            onCopy={onCopy}
            onOpenPage={onOpenPage}
            onBack={onBack}
            onCancel={onCancel}
          />
        ) : screen.kind === "error" ? (
          <ConnectScreen
            description="The sign-in did not finish."
            footer={
              <>
                <Button variant="ghost" size="sm" onClick={onCancel}>
                  Cancel
                </Button>
                <Button size="sm" onClick={onRetry}>
                  Try again
                </Button>
              </>
            }
          >
            <Callout tone="error" role="alert">
              {screen.message}
            </Callout>
          </ConnectScreen>
        ) : (
          <ConnectArrival
            arrival={screen.arrival}
            server={screen.server}
            onSwitchOrg={onSwitchOrg}
            onClose={onClose}
          />
        )}
      </DialogContent>
    </Dialog>
  );
}
