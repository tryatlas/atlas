// The strips stacked over the composer's input: sleep / retry pills and the
// bars that explain why the input below cannot send right now.

import { RetryPill } from "./retry-pill";
import { SleepPill } from "./sleep-pill";
import { RemovedAgentBar } from "./removed-agent-bar";
import { BranchChangedBar } from "./branch-changed-bar";
import { ModeRestoreBar } from "./mode-restore-bar";
import { RcDriverBar } from "./rc-driver-bar";

export function ComposerNotices({ tabId }: { tabId: string }) {
  return (
    <>
      {/* The turn the computer slept through, while it is still going. */}
      <SleepPill tabId={tabId} />
      {/* Transient-failure retry countdown . */}
      <RetryPill tabId={tabId} />

      {/* The tab's agent was uninstalled — same strip, same reason: the
          input below cannot send until the chat is switched. */}
      <RemovedAgentBar tabId={tabId} />

      {/* A resume could not restore the user's mode: nothing sends until
          they pick one. */}
      <ModeRestoreBar tabId={tabId} />

      {/* The last turn moved the checkout to another branch: the next
          message would run there. */}
      <BranchChangedBar tabId={tabId} />

      {/* Someone else holds the remote-control seat, or asks for it. */}
      <RcDriverBar tabId={tabId} />
    </>
  );
}
