import type { ReactNode } from "react";
import { Download } from "lucide-react";
import { AgentMonogram, Button, ExternalAgentMark, Icon, Spinner } from "@tryatlas/design";

export interface AgentOffer {
  id: string;
  label: string;
  iconDataUrl: string | null;
  platformSupported: boolean;
}

/** The empty session of a user with no agent installed: a few well-known ones
 *  to install, and the way to the rest. `backdrop` is the glow behind it. */
export function NoAgentStateView({
  backdrop,
  offers,
  loading,
  installing,
  onInstall,
  onBrowse,
}: {
  backdrop: ReactNode;
  offers: readonly AgentOffer[];
  /** The agent registry has not answered yet, so an empty list means nothing. */
  loading: boolean;
  /** The offer being installed; the others wait for it. */
  installing: string | null;
  onInstall: (offer: AgentOffer) => void;
  onBrowse: () => void;
}) {
  return (
    // No entrance animations, for the reason `WelcomeStateView` gives.
    <div className="relative flex h-full items-center justify-center overflow-hidden px-6">
      {backdrop}
      <div className="relative flex w-full max-w-[440px] flex-col items-start">
        <h2 className="text-xl font-semibold tracking-tight text-foreground">
          Add an agent to start
        </h2>
        <p className="mt-1 text-sm text-muted-foreground">
          Atlas works with the coding agent you choose. Pick one to install it and start chatting.
        </p>

        {offers.length > 0 ? (
          <ul className="mt-6 flex w-full flex-col gap-2" aria-label="Suggested agents">
            {offers.map((offer) => {
              const busy = installing === offer.id;
              return (
                <li
                  key={offer.id}
                  className="flex items-center gap-3 rounded-lg border border-border bg-card px-3 py-2"
                >
                  {/* Registry icons are monochrome `currentColor` art, so the
                      container's text colour decides legibility. */}
                  <span className="flex size-7 shrink-0 items-center justify-center rounded-md border border-border-subtle text-secondary-foreground">
                    {offer.iconDataUrl ? (
                      <ExternalAgentMark dataUrl={offer.iconDataUrl} size={16} />
                    ) : (
                      <AgentMonogram label={offer.label} size={16} />
                    )}
                  </span>
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-sm font-medium text-foreground">
                      {offer.label}
                    </span>
                    {!offer.platformSupported && (
                      <span className="block text-xs text-muted-foreground">
                        No build for this platform
                      </span>
                    )}
                  </span>
                  <Button
                    size="sm"
                    variant="outline"
                    aria-label={`Install ${offer.label}`}
                    disabled={!offer.platformSupported || installing !== null}
                    onClick={() => onInstall(offer)}
                  >
                    {busy ? <Spinner size="sm" label="" /> : <Icon icon={Download} size="xs" />}
                    {busy ? "Installing…" : "Install"}
                  </Button>
                </li>
              );
            })}
          </ul>
        ) : loading ? (
          <div role="status" className="mt-6 flex items-center gap-2 text-sm text-muted-foreground">
            <Spinner size="sm" label="" />
            Loading agents…
          </div>
        ) : (
          <p className="mt-6 text-sm text-muted-foreground">
            Suggestions couldn&apos;t be loaded. You can still add an agent from Settings.
          </p>
        )}

        <Button className="mt-4" size="sm" variant="ghost" onClick={onBrowse}>
          Browse all agents
        </Button>
      </div>
    </div>
  );
}
