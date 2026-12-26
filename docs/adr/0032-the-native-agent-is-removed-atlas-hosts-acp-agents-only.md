# ADR-0032: The native agent is removed; Atlas hosts ACP agents only

**Status:** Accepted (2026-12-26). Supersedes ADR-0003, ADR-0004, ADR-0007, ADR-0011 and
ADR-0013 in full. Amends ADR-0002 (there is no longer an agent a fresh profile is guaranteed to
have), ADR-0012 and ADR-0020 (no agent gets Atlas's tool servers over in-process HTTP; every
agent reaches them through the stdio bridge), and ADR-0014 (outward organisation actions are
removed, see below).

**For agents:** there is no `crates/atlas-native-agent`, no `vendor/atlas-engine`, no
`atlas-engine-*` crate and no Atlas gateway client. Every agent is an ACP agent the user
installed. `"atlas-agent"` survives only as a string in rows written before this change. Do not
add a fallback agent: "no agent installed" is a state the UI renders.

## Context

Atlas shipped one agent of its own, Atlas Agent: a one-time port of an agent engine
(`vendor/atlas-engine`, about 110 crates) driven in-process from `crates/atlas-native-agent`,
talking to an Atlas-run model gateway. Beside it, Atlas hosted whatever ACP agents the user
installed.

Carrying both was the cost. The engine was most of the workspace's compile time and most of CI,
needed its own lint config, sandbox helper, Linux packaging dependency (bubblewrap) and three
contract suites, and every agent feature had to be built twice: once on the ACP seam and once
for the engine. The team's work is in managing ACP agents well, and the native agent was taking
the time that work needs.

## Decision

- **The native agent and the engine are deleted.** `crates/atlas-native-agent` and
  `vendor/atlas-engine` leave the tree, with their CI jobs, contract suites, lint config and
  the bubblewrap packaging.
- **The agent seam has no native slot.** `AgentManager` holds external agents only. Capability
  is still discovered over the wire (ADR-0002), now with no exception.
- **A fresh profile has no agent.** The chat view suggests a short list of well-known ACP agents
  to install (`src/features/agents/lib/featured-agents.ts`). Nothing is pre-seeded or spawned,
  and no agent is a fallback: a setting naming an agent that is not installed resolves to
  nothing, and the UI says so.
- **Atlas no longer calls the model gateway.** The entitlement check, the gateway model
  catalogue and its cache, and the gateway route of memory extraction are removed. Memory
  extraction runs on the provider the user configured, or not at all.
- **Outward organisation actions are removed for now.** `org_send` and `org_comment_reply` asked
  the user before each call, which only the native connection could do: an ACP connection cannot
  ask per tool. Bringing them back needs a per-tool approval path for ACP and is separate work.
- **The UI and organisation tool servers stay, offered to no one.** Only the in-process
  connection carried UI control and organisation access; an ACP connection carries neither, on
  purpose (ADR-0012, ADR-0014). Offering either to a third-party agent is a permission decision
  this ADR does not make. Their two settings are kept, out of the Settings window.
- **Old `atlas-agent` threads are dropped from the thread list** by a thread-metadata migration,
  as ADR-0011's V3 step did for the id before it. Their transcripts were engine rollouts that
  only engine code could replay. The engine's home directory is left on disk untouched; Atlas
  deletes nothing of the user's.
- **The session-delta wire is unchanged.** Fields only the native agent filled (quota windows,
  rewind) stay: the wire is additive-only, and removing them is a separate breaking change.

## Consequences

- A user who only ever used Atlas Agent opens the app to an install suggestion, not a composer.
- Memory extraction, PR review guides and anything else that defaulted to Atlas Agent need an
  installed ACP agent or a configured provider.
- `"atlas-agent"` remains in the memory corpus and in captured sessions as a source tag. Readers
  keep recognising it; nothing writes it.
- The Linux packages stop depending on bubblewrap, and the app binary is no longer a sandbox
  helper for anything.
