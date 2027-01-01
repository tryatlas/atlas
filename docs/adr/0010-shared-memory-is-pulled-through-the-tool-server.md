# ADR-0010: Shared memory reaches an agent only through the memory tool server

**Status:** Accepted (2026-09-21). Branch `feat/shared-memory-unification`, after spec #77's thirteen tickets landed. Amended by ADR-0020: an ACP agent gets the server through the stdio bridge whatever it advertises; only the in-process native agent gets it over HTTP. ADR-0019 is the bridge itself. Three tools were added after the table below: `memory_history`, `memory_why` and `memory_feedback`; `CONTEXT.md` lists the current set. Amended 2026-12-06: `memory_changes` takes an optional `wait_seconds` (at most 30) and returns as soon as another session writes, and every other tool result carries `changedSince` when other sessions wrote after this session's last look (see "Waiting for another session" below). Amended 2026-12-27: Atlas also tells an agent, outside the server's own instructions, to use the tools (see "Telling every agent to pull" below); no memory content is pushed.

**For agents:** this supersedes the "Push" row of `docs/archive/shared-memory-system.md (deleted; last in git at 9459428b)` § "Outcome in one page" and rounds 2–3 decisions Q14, Q4 (reopened) and Q15 there. Nothing is prepended to a prompt any more. If a regression is traced to memory not reaching an agent, look at the tool server (`src-tauri/src/commands/memory_server/`) and its instructions, not at `agents_send`.

## Context

Until now memory reached an agent two ways at once:

1. **Push.** `agents_send` composed an `<atlas-memory>` envelope in front of the user's words: on a session's first send a briefing (working memory, a ranked durable index, the curated pack from foreign memory files, the previous session's tail), on later turns the delta by a per-session sync clock, and on every turn a retrieval-augmented block for the user's message.
2. **Pull.** The in-process MCP memory tool server (#82, #83), handed to every agent that advertises HTTP MCP, with four tools: `memory_search`, `memory_remember`, `memory_forget`, `memory_list`.

Two paths meant two truths. The push path had to guess what a turn needed, paid its cost on every send (retrieval before the agent could start, a hard 6 s + 8 s budget), moved slash commands off byte 0 unless special-cased, echoed Atlas's own text back through agents' transcripts (the pollution loop #78 had to fix at every reader), and made the sync clock a property of the send path rather than of the agent's session. The pull path was the better mechanism but under-specified: an agent had no way to ask for "what the prompt used to carry" and nothing told it to look first.

The runtime check #79 left open is answered: both agents in use advertise HTTP MCP (`http_mcp=true` for Atlas Agent and Claude Code in the 2026-09-21 log), and both surface an MCP server's `instructions` to the model — Claude Code as "MCP Server Instructions", the engine as the description of the tool namespace (`codex-mcp/src/rmcp_client.rs`, `regular_mcp_tool_info_from_listed_tool`).

## Decision

**One way: the agent pulls.** `agents_send` sends the user's text exactly as typed. It keeps only the write half of memory: registering the session so its deltas are captured.

**The tool server is organised as a protocol, read tools first, write tools last:**

| tool | what it answers |
|------|-----------------|
| `memory_briefing()` | what the first send used to carry: the active plan, files changed newest first, the ranked durable index (capped lines), the curated pack (`projectMemory`) and the previous session's tail (`recentSession`). Sets the session's clock. |
| `memory_changes()` | what *other* sessions wrote or edited since this session last looked (its briefing or its last call here). The session's own writes are left out. |
| `memory_search(query, kinds?, limit?)` | the record plus the project's indexed documents — what the per-turn retrieval block searched. |
| `memory_get(id)` | one entry in full; expands an index line. |
| `memory_list(kind?, limit?)` | the newest entries. |
| `memory_remember(kind, content, key?)` | a durable memory (unchanged). |
| `memory_forget(id)` | delete one entry (unchanged). |

**The server's `instructions` carry the protocol** (`memory_server::INSTRUCTIONS`): call `memory_briefing` first in a session; `memory_search` before asking the user about history or repeating an approach that may have failed; `memory_changes` when resuming; `memory_remember` when deciding, learning, failing or mapping the system; never copy results into the agent's own memory files. With nothing pushed, this text is what makes memory reach the model, so it is tested as part of the surface.

**The per-session clock moves into the server** (`SessionClocks`, keyed by session id, the newest `updated_at` the session has seen), set by a briefing or a changes call and dropped when the session ends through the same lifecycle hook that revokes the token.

**The module is split by concern:** `memory_server/{mod, tools, briefing, tests}.rs`, with the listener, the tokens and the offer in `tool_servers/`, which the memory server shares with Atlas's other tool servers. The first-look extras stay app-owned (`agents.rs::build_bootstrap`, within an 8 s budget) and reach the server through a `Sources::bootstrap` seam, like the index already did.

## Consequences

- **Deleted:** `memory_briefing.rs`, `memory_inject.rs`, the envelope composer and slash-command guard in `memory_pack.rs`, the retrieval block composer in `memory_retrieve.rs`, and the first-send / sync-clock / dedup state in `MemorySharingState`. Roughly 2,000 lines of push machinery and their budget tests.
- **Kept:** the `<atlas-memory>` envelope constants and every reader's strip (`atlas_agent_transcript::strip_injected_context`, the frontend `stripInjectedContext`). Transcripts and memory files written while Atlas pushed still carry the envelope, and readers must keep taking it off.
- **Capability drift, accepted by the user (2026-09-21), reversing #77's "no capability lost" constraint for the read side:** an agent that never calls a tool gets no memory. Per-turn retrieval no longer happens on its own; it happens when the agent calls `memory_search`. An ACP agent that does not advertise HTTP MCP gets no memory at all (none in use today; a stdio bridge stays the out-of-scope follow-up).
- **The native agent's turn now depends on its MCP servers being up.** The bounded wait for host MCP servers before a turn (`EngineSessions::wait_for_mcp_servers`, 5 s) went from a nicety to the thing that makes the first prompt see memory.
- The sharing toggle still gates everything: with it off, no server is offered, reads answer empty, writes are refused.
- Nothing about the store, the kinds, capture, the extractor, promotion, imports or the Memory panel changes.

## Waiting for another session (amendment, 2026-12-06)

Pull-only has a cost the agent study measured: two sessions started together each read the briefing before the other had recorded anything, and nothing told either of them afterwards. The second session honoured the first's decisions in 4 of 10 runs.

- Every tool result except the briefing and `memory_changes` carries `"changedSince": {"count", "note"}` when other sessions wrote or forgot after this session's last look. Counted up to 20.
- `memory_changes` takes `wait_seconds` (0 to 30). When nothing is new it re-checks the record's indexed change query every 250 ms and returns as soon as another session writes, when the time is up, or when the session ends (its clock is dropped).
- The instructions' point 3 says: if memory has nothing on something you were told is already decided, call `memory_changes` with a wait before concluding it is not recorded.

With these, the same 10 runs succeeded in 9. It is still pull: an agent that never calls again is not reached. A push was not chosen because the stdio bridge does not forward server-initiated messages (ADR-0019) and the agents in use do not show them to their model. Polling costs one indexed query per waiting session every 250 ms; a per-scope notify is the alternative if that ever matters.

## Telling every agent to pull (amendment, 2026-12-27)

"The server's `instructions` carry the protocol" holds only for an agent that acts on a server's instructions, and Codex does not. An ordinary task that never mentions memory, with one correction from the user in it, run three times per agent against a stand-in server:

| what the agent was told | Claude Code | OpenCode | Codex |
|---|---|---|---|
| instructions as they were: read / saved the correction | 0/4, 4/4 | 2/3, 3/3 | 0/3, 0/3 |
| instructions opening with the routine | 3/3, 3/3 | 3/3, 3/3 | 0/3, 0/3 |
| the routine as a system prompt as well | 3/3, 3/3 | takes none | 3/3, 3/3 |

So the routine (when to read, when to save: `memory_server::GUIDANCE`, about 90 words) opens the instructions, and goes a second way with every session that is offered the server:

- **An agent that advertises ACP's `sessionCapabilities.systemPrompt`** gets it there, in `append` mode, on `session/new` and again on every load and resume.
- **An agent that does not, but takes embedded context,** gets it once, as a resource behind the first message of a new session. A slash command goes without it, and a message that fails leaves it for the next. It is added in the connection (`atlas-agent-servers`), below the thread, so Atlas's transcript, titles, capture and extraction hold only what the user typed; `without_note` takes it off when an agent plays the conversation back. The agent's own history does keep it: opened in that agent's own interface, the first message shows the note.
- **Any other agent** has the server's instructions alone.

This is decided by what the agent advertises, never by which agent it is (ADR-0002).

It is not the push this record removed. That one put memory *content* in front of the user's words on every send, guessed what a turn needed, and paid retrieval each time. This is a fixed text with no memory in it, sent once, behind the user's words. Attaching the briefing itself was tried and worked no better than the routine (3 of 3 either way), so the briefing stays pulled.

An agent that ignores all of it still gets no memory. The Memory panel's Activity tab now shows it: per agent, how many sessions read memory and how much each saved, since Atlas started.
