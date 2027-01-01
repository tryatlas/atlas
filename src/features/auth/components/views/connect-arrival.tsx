import { Check } from "lucide-react";
import { Avatar, AvatarFallback, Button, Icon } from "@tryatlas/design";
import { initials } from "@/features/comms/lib/derive";
import { serverName } from "../../lib/server-name";
import { ConnectScreen } from "./connect-screen";

/** Who signed in, and the organisation of theirs to go to when the one on
 *  screen is kept on this computer. */
export interface Arrival {
  /** `null` until the first profile fetch. */
  name: string | null;
  /** "Admin of dev", when the account's organisations are known. */
  membership: string | null;
  /** The move on offer, or `null` when there is none to make. */
  offer: { from: string; to: string } | null;
}

/** Signed in. */
export function ConnectArrival({
  arrival,
  server,
  onSwitchOrg,
  onClose,
}: {
  arrival: Arrival;
  /** The self-hosted server signed in to; `null` for Atlas Cloud. */
  server: string | null;
  /** Take the organisation on offer. */
  onSwitchOrg: () => void;
  onClose: () => void;
}) {
  return (
    <ConnectScreen
      title="You're signed in"
      description={`on ${serverName(server)}`}
      footer={
        arrival.offer ? (
          <>
            <Button variant="ghost" size="sm" onClick={onClose}>
              Stay in {arrival.offer.from}
            </Button>
            <Button size="sm" onClick={onSwitchOrg}>
              Switch to {arrival.offer.to}
            </Button>
          </>
        ) : (
          <Button size="sm" onClick={onClose}>
            Done
          </Button>
        )
      }
    >
      <ArrivalNote arrival={arrival} />
    </ConnectScreen>
  );
}

/** Who signed in, and the organisation to go to if the one on screen is not
 *  on this server. */
function ArrivalNote({ arrival }: { arrival: Arrival }) {
  const { name } = arrival;
  return (
    <div className="flex flex-col gap-3">
      <div className="flex items-center gap-2.5">
        {name && (
          <Avatar size="lg">
            <AvatarFallback>{initials(name)}</AvatarFallback>
          </Avatar>
        )}
        <div className="min-w-0 flex-1">
          {name && <p className="truncate text-sm font-medium text-foreground">{name}</p>}
          {arrival.membership && (
            <p className="truncate text-xs text-muted-foreground">{arrival.membership}</p>
          )}
        </div>
        <span className="flex items-center gap-1 text-xs font-medium text-success">
          <Icon icon={Check} size="sm" />
          Connected
        </span>
      </div>
      {arrival.offer && (
        <p className="rounded-md border border-border bg-background px-3 py-2.5 text-xs text-secondary-foreground">
          You're in <span className="font-medium text-foreground">{arrival.offer.from}</span>, which
          stays on this computer. To sync projects with this account, work in{" "}
          <span className="font-medium text-foreground">{arrival.offer.to}</span>.
        </p>
      )}
    </div>
  );
}
