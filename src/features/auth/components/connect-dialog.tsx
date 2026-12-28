import { useAuthStore } from "../stores/auth-store";
import { ConnectDialogView } from "./views/connect-dialog-view";
import { openUrl } from "@tauri-apps/plugin-opener";
import { toast } from "sonner";

/** The connecting dialog's container (see `ConnectDialogView` for why the
 *  device code is the content). Mounted once, in `App.tsx`. */
export function ConnectDialog() {
  const open = useAuthStore((s) => s.dialogOpen);
  const snapshot = useAuthStore((s) => s.snapshot);
  const error = useAuthStore((s) => s.error);
  const starting = useAuthStore((s) => s.starting);
  const choice = useAuthStore((s) => s.choice);
  const { cancelSignIn, closeDialog, setChoice, submitChoice, chooseAgain } = useAuthStore(
    (s) => s.actions,
  );

  const connecting = snapshot.status === "connecting" ? snapshot : null;

  return (
    <ConnectDialogView
      open={open}
      onOpenChange={(next) => {
        // Closing the dialog abandons the attempt. Leaving a poll loop running
        // against a request the user visibly cancelled would be dishonest.
        if (!next) void cancelSignIn();
      }}
      done={snapshot.status === "signed-in" && !choice}
      error={error}
      code={connecting}
      serverUrl={connecting?.server.url ?? null}
      choice={choice}
      onChoice={setChoice}
      onContinue={() => void submitChoice()}
      onOpenSetup={(url) =>
        void openUrl(url).catch(() => toast.error("Could not open your browser."))
      }
      starting={starting}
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
