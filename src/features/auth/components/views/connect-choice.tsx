import { Cloud, Server } from "lucide-react";
import {
  Button,
  Callout,
  Field,
  FieldDescription,
  FieldLabel,
  Icon,
  Input,
  Pill,
  RadioCard,
  RadioGroup,
  Spinner,
} from "@tryatlas/design";
import { serverName, type ServerChoice } from "../../lib/server-name";
import { ConnectScreen } from "./connect-screen";

export type ChoiceChange = Partial<Pick<ServerChoice, "kind" | "address">>;

const FORM_ID = "connect-server-choice";

/** Which server: the first step, asked every time. */
export function ConnectChoice({
  choice,
  recent,
  cloudHost,
  checking,
  onChoice,
  onContinue,
  onOpenSetup,
  onCancel,
}: {
  choice: ServerChoice;
  recent: readonly string[];
  cloudHost: string;
  checking: boolean;
  onChoice: (change: ChoiceChange) => void;
  onContinue: () => void;
  onOpenSetup: (url: string) => void;
  onCancel: () => void;
}) {
  const answer = choice.kind === "selfHosted" ? choice.probe?.kind : undefined;
  return (
    <ConnectScreen
      description="Where is your account?"
      step={1}
      footer={
        <>
          <Button variant="ghost" size="sm" onClick={onCancel}>
            Cancel
          </Button>
          <Button
            size="sm"
            type="submit"
            form={FORM_ID}
            disabled={checking || (choice.kind === "selfHosted" && !choice.address.trim())}
          >
            {checking && <Spinner size="sm" label="" />}
            {answer === "elsewhere"
              ? "Use this address"
              : answer === "refused"
                ? "Try again"
                : "Continue"}
          </Button>
        </>
      }
    >
      <ServerChoiceForm
        choice={choice}
        recent={recent}
        cloudHost={cloudHost}
        checking={checking}
        onChoice={onChoice}
        onSubmit={onContinue}
        onOpenSetup={onOpenSetup}
      />
    </ConnectScreen>
  );
}

/** Atlas Cloud, or a server by its address, and what came of checking it. */
function ServerChoiceForm({
  choice,
  recent,
  cloudHost,
  checking,
  onChoice,
  onSubmit,
  onOpenSetup,
}: {
  choice: ServerChoice;
  recent: readonly string[];
  cloudHost: string;
  checking: boolean;
  onChoice: (change: ChoiceChange) => void;
  onSubmit: () => void;
  onOpenSetup: (url: string) => void;
}) {
  const { probe } = choice;
  return (
    <form
      id={FORM_ID}
      className="flex flex-col gap-3"
      onSubmit={(e) => {
        e.preventDefault();
        onSubmit();
      }}
    >
      <RadioGroup
        density="compact"
        aria-label="Where is your account?"
        value={choice.kind}
        onValueChange={(kind) => onChoice({ kind: kind as ServerChoice["kind"] })}
      >
        <RadioCard
          value="cloud"
          title={<OptionTitle icon={Cloud}>Atlas Cloud</OptionTitle>}
          description={`Hosted by Atlas at ${cloudHost}`}
        />
        <RadioCard
          value="selfHosted"
          title={<OptionTitle icon={Server}>Local server</OptionTitle>}
          description="A server you or your team runs"
        />
      </RadioGroup>
      {choice.kind === "selfHosted" && (
        <Field>
          <FieldLabel htmlFor="connect-server-address">Server address</FieldLabel>
          <Input
            id="connect-server-address"
            autoFocus
            autoCapitalize="none"
            autoCorrect="off"
            spellCheck={false}
            className="font-mono"
            value={choice.address}
            onChange={(e) => onChoice({ address: e.target.value })}
            aria-invalid={probe?.kind === "refused" || undefined}
          />
          {probe?.kind === "refused" ? (
            <Callout tone="error" role="alert">
              {probe.message}
            </Callout>
          ) : probe?.kind === "elsewhere" ? (
            <Callout tone="info">{probe.message}</Callout>
          ) : probe?.kind === "needsSetup" ? (
            <Callout>
              <p>{probe.message}</p>
              <Button
                variant="outline"
                size="xs"
                className="mt-1.5"
                onClick={() => onOpenSetup(probe.setupUrl)}
              >
                Open its setup page
              </Button>
            </Callout>
          ) : (
            <FieldDescription>
              {checking
                ? `Checking ${choice.address}…`
                : "The address you open it at in your browser."}
            </FieldDescription>
          )}
          {recent.length > 0 && (
            <div className="flex flex-wrap items-center gap-1.5 text-xs text-muted-foreground">
              Recent
              {recent.map((url) => (
                <Pill
                  key={url}
                  render={<button type="button" />}
                  className="cursor-pointer font-mono"
                  title={url}
                  onClick={() => onChoice({ address: url })}
                >
                  {serverName(url)}
                </Pill>
              ))}
            </div>
          )}
        </Field>
      )}
    </form>
  );
}

function OptionTitle({ icon, children }: { icon: typeof Cloud; children: React.ReactNode }) {
  return (
    <span className="flex items-center gap-1.5">
      <Icon icon={icon} size="sm" className="text-secondary-foreground" />
      {children}
    </span>
  );
}
