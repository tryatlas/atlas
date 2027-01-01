import { useEffect, useState } from "react";
import { Check, Copy, ExternalLink } from "lucide-react";
import { Button, Icon, Spinner } from "@tryatlas/design";
import { cn } from "@/lib/utils";
import { serverName } from "../../lib/server-name";
import { BackButton, ConnectScreen } from "./connect-screen";

export interface DeviceCode {
  userCode: string;
  verificationUri: string;
}

/** The code to approve in the browser, and the wait for it. */
export function ConnectCode({
  code,
  server,
  starting,
  onCopy,
  onOpenPage,
  onBack,
  onCancel,
}: {
  /** `null` for the moment before there is one. */
  code: DeviceCode | null;
  /** The self-hosted server the code is for; `null` for Atlas Cloud. */
  server: string | null;
  starting: boolean;
  /** Copies the code; resolves whether it landed. */
  onCopy: () => Promise<boolean>;
  /** Open the approval page again. */
  onOpenPage: () => void;
  onBack: () => void;
  onCancel: () => void;
}) {
  const [copied, setCopied] = useState(false);

  // Revert the button to "Copy" a moment after a copy, so a user who returns to
  // this dialog to copy again is not looking at a tick that says it is done.
  useEffect(() => {
    if (!copied) return;
    const t = setTimeout(() => setCopied(false), 2000);
    return () => clearTimeout(t);
  }, [copied]);

  return (
    <ConnectScreen
      description={`Approve this device on ${serverName(server)}`}
      step={3}
      footer={
        <>
          {code && <BackButton onBack={onBack} />}
          <Button variant="ghost" size="sm" onClick={onCancel}>
            Cancel
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-4">
        {code && (
          <>
            <CodeStep mark={copied ? "done" : "1"} title="Copy this code">
              {/* `select-all` so a click-drag grabs the whole code and
                        nothing else — the clipboard button is the fast path,
                        not the only one, and it can be refused by the OS. */}
              <div className="mt-1.5 flex items-center gap-2 rounded-md border border-border bg-background px-3 py-2">
                <p className="min-w-0 flex-1 select-all font-mono text-xl tracking-widest text-foreground">
                  {code.userCode}
                </p>
                <Button
                  variant="outline"
                  size="xs"
                  onClick={() => {
                    void onCopy().then((ok) => ok && setCopied(true));
                  }}
                >
                  {copied ? (
                    <>
                      <Icon icon={Check} size="sm" className="text-success" />
                      Copied
                    </>
                  ) : (
                    <>
                      <Icon icon={Copy} size="sm" />
                      Copy code
                    </>
                  )}
                </Button>
              </div>
            </CodeStep>

            {/* "Approve" is the literal button label on the web page.
                      Naming it means the instruction ends at something the
                      user can point at rather than at a step they have to
                      recognise — and it has to be changed here whenever it
                      changes there. */}
            <CodeStep mark="2" title="Paste it in your browser and press Approve">
              <p className="text-xs text-muted-foreground">
                The page opened at{" "}
                <span className="font-mono break-all text-secondary-foreground">
                  {code.verificationUri}
                </span>
              </p>
            </CodeStep>
          </>
        )}

        <div className="flex items-center gap-2 text-xs text-secondary-foreground">
          <Spinner size="md" label="" />
          <span className="flex-1">
            {starting ? "Starting…" : "Waiting for you to approve in the browser…"}
          </span>
          {code && (
            <Button variant="outline" size="xs" onClick={onOpenPage}>
              <Icon icon={ExternalLink} size="sm" />
              Open page again
            </Button>
          )}
        </div>
      </div>
    </ConnectScreen>
  );
}

/** One numbered step of approving the code. */
function CodeStep({
  mark,
  title,
  children,
}: {
  mark: "1" | "2" | "done";
  title: string;
  children: React.ReactNode;
}) {
  return (
    <div className="flex gap-2.5">
      <span
        aria-hidden="true"
        className={cn(
          "flex size-5 shrink-0 items-center justify-center rounded-full border text-2xs font-medium",
          mark === "done"
            ? "border-foreground bg-foreground text-background"
            : "border-border bg-background text-secondary-foreground",
        )}
      >
        {mark === "done" ? <Icon icon={Check} size="xs" /> : mark}
      </span>
      <div className="min-w-0 flex-1">
        <p className="text-sm font-medium text-foreground">{title}</p>
        {children}
      </div>
    </div>
  );
}
