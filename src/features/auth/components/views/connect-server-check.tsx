import { Badge, Button, Callout, StatusDot } from "@tryatlas/design";
import { describeFeatures, serverName, type UnencryptedServer } from "../../lib/server-name";
import { BackButton, ConnectScreen } from "./connect-screen";

/** A server reached over plain http: what it is, and the risk, before anything
 *  is sent to it. */
export function ConnectServerCheck({
  server,
  onContinue,
  onBack,
  onCancel,
}: {
  server: UnencryptedServer;
  onContinue: () => void;
  onBack: () => void;
  onCancel: () => void;
}) {
  return (
    <ConnectScreen
      description="Check the server"
      step={2}
      footer={
        <>
          <BackButton onBack={onBack} />
          <Button variant="ghost" size="sm" onClick={onCancel}>
            Cancel
          </Button>
          <Button size="sm" onClick={onContinue}>
            Sign in anyway
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-2">
        <FoundServer url={server.url} edition={server.edition} features={server.features} />
        <Callout tone="warning" role="alert">
          <p className="font-medium">This connection is not encrypted</p>
          <p>{server.message}</p>
        </Callout>
      </div>
    </ConnectScreen>
  );
}

/** The server that answered: its address, which Atlas it is, and what it has. */
function FoundServer({
  url,
  edition,
  features,
}: {
  url: string;
  edition: string | null;
  features: Record<string, boolean>;
}) {
  const { has, lacks } = describeFeatures(features);
  return (
    <div className="rounded-md border border-border bg-background px-3 py-2.5">
      <div className="flex items-center gap-2">
        <StatusDot tone="success" size="sm" />
        <span className="min-w-0 truncate font-mono text-xs font-medium text-foreground">
          {serverName(url)}
        </span>
        {edition && (
          <Badge variant="outline" className="capitalize">
            {edition}
          </Badge>
        )}
      </div>
      {(has.length > 0 || lacks.length > 0) && (
        <dl className="mt-2 flex flex-col gap-0.5 border-t border-border pt-2 text-xs text-secondary-foreground">
          {has.length > 0 && (
            <div>
              <dt className="inline font-medium text-foreground">Has </dt>
              <dd className="inline">{has.join(", ")}</dd>
            </div>
          )}
          {lacks.length > 0 && (
            <div>
              <dt className="inline font-medium text-foreground">Doesn't have </dt>
              <dd className="inline">{lacks.join(", ")}</dd>
            </div>
          )}
        </dl>
      )}
    </div>
  );
}
