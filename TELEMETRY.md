# Telemetry

Atlas collects usage data to find out what breaks and what gets used. This file is
the complete catalog: every event, every property, and the list of things that are
never collected under any circumstance.

If something is not in the table below, Atlas does not send it. If you find something
that contradicts this file, that is a bug — please open an issue.

- Emitter: [`src-tauri/src/telemetry/mod.rs`](src-tauri/src/telemetry/mod.rs) (Rust, all product events)
- Per-turn analytics: [`src-tauri/src/commands/agent_analytics.rs`](src-tauri/src/commands/agent_analytics.rs)
- Crash reporter: [`src/features/telemetry/posthog-client.ts`](src/features/telemetry/posthog-client.ts) (renderer failures only)
- Backend: [PostHog](https://posthog.com)

> **What changed in 0.2.4.** Through 0.2.3 this document promised that telemetry was
> anonymous permanently, and that signing in to an Atlas account would never be
> linked to it. **That is no longer true, and the change was deliberate.** Signing in
> now attributes your usage data to your account, and merges the anonymous history
> from that device into it. The consent toggle still governs everything: with it off,
> nothing is sent, and signing in sends nothing. See
> [Identity](#identity-one-device-plus-your-account-when-you-sign-in).

---

## Consent

The toggle is **Settings → General → "Share usage data"**. It defaults to **ON**, the
same opt-out posture as VS Code and Zed, and it can be turned off at any time — the
change takes effect immediately, without a restart.

With the toggle off, `capture()` returns before anything is queued. Nothing is
buffered for later, and nothing is sent. Switching it off also discards whatever was
captured earlier and still waiting in the send queue (the queue flushes every few
seconds): only the `telemetry_opt_out` marker itself is sent.

A second toggle, **"Link usage data to my account"**, controls only the account
linkage below. Turning it off keeps you on the anonymous device identity even while
signed in. It cannot un-merge history PostHog has already attributed.

A build with no PostHog key resolved is **inert**: the client is constructed dead, the
frontend never loads `posthog-js` at all, and both toggles do nothing. Source builds
are inert unless you supply your own key (see [Self-hosting](#self-hosting-and-opting-out-entirely)).

---

## Identity: one device, plus your account when you sign in

**Signed out**, the identity is a single random UUID stored in
`<app_config_dir>/device.json`, generated on first launch. It is the PostHog
`distinct_id` for both the Rust emitter and the renderer's crash reporter, so one
machine maps to one person. It is not derived from your machine, your hardware, your
account, or anything about you — it is random bytes in a file. **Delete `device.json`
to reset your analytics identity.**

(Before 0.2.4 this id lived in `state.json`, where a bug wiped it on every settings
change — so a single install appeared in PostHog as a crowd of one-launch strangers.
An install upgrading from 0.2.3 keeps the id it already had.)

**A dev-profile build is a separate install.** `bun run dev:app` runs as "Atlas Dev",
with its own `<app_config_dir>` and its own `~/.config/atlas-dev/config.toml` (see
[CONTRIBUTING.md](CONTRIBUTING.md)). When a PostHog key resolves for it (from the
environment or a `.env` in your checkout; the installed app's `telemetry.json` is in
the other app dir), it sends telemetry like any other build, under a device id of its
own, so PostHog sees it as a second device beside your installed Atlas. Its "Share
usage data" toggle is its own too, and starts at the default rather than at what you
chose in the installed app. Without a key it is inert, like any source build, and it
never runs the update check.

**Signed in**, Atlas sends PostHog an `$identify` that switches the identity to your
Atlas account id and carries `$anon_distinct_id` — the device id. PostHog **merges the
device person into the account person**, which means events that device sent _before_
you signed in are re-attributed to your account. That is retroactive, it is what
"merge" means, and it is stated here rather than buried because the previous version
of this document promised the opposite.

Signing out reverts to the device identity. It does not un-merge anything.

Two things still hold:

- **An install that has never opted in sends nothing extra as a result of signing
  in.** Identity is consent-gated like everything else. The account feature is not a
  telemetry backdoor.
- **Your avatar path is never sent.** It is an absolute local path, and paths do not
  leave your machine.

---

## Common properties

Every event carries these, and nothing else implicitly:

| Property         | Value                                                                   |
| ---------------- | ----------------------------------------------------------------------- |
| `$lib`           | `atlas-rust` (Rust emitter) or `atlas-js` (renderer crash reporter)     |
| `app_version`    | Atlas version, e.g. `0.2.4`                                             |
| `os`             | `macos`, `linux`, `windows`                                             |
| `arch`           | `aarch64`, `x86_64`                                                     |
| `$groups`        | `{ organisation: <local org id> }` — whenever an Organization is active |
| `atlas_org_id`   | The same local Organization id, as a plain property                     |
| `atlas_org_kind` | `cloud` (the org is synced) or `local` (it exists only on this machine) |

**Organization scoping.** Every event is attributed to the Organization you are
working in, so usage can be read per tenant rather than as one global stream.
That includes **local-only orgs and events sent while signed out** — the active
Organization is a local fact, not an account one. The id that travels is always
the _local_ id: a random UUID this install minted, meaningless to anyone else.

A **local** org's **name is never sent** — it is a string you typed into a box on
your own machine. Only a synced org's name and your role in it are sent, and only
via `$groupidentify` (both are already server-side and shared with everyone in
that org).

PostHog also records the ingest timestamp and the request's IP, which it uses for
coarse geo-resolution. Atlas sends no other device, network, or locale information.

---

## Event catalog

This catalog is generated from `src-tauri/telemetry-events.toml`, the one
registry of every event Atlas may send and every property each may carry. The
same file is what Atlas checks an event against before it leaves: a property it
does not declare is dropped, never sent.

Usage events are sent by the Rust side only. The interface's own events (a tab
opened, a menu item chosen) are passed to Rust, checked against the registry,
and sent from there, with the same consent gate and the same common properties.
`posthog-js` is loaded in the window for **crash reporting only**: autocapture,
pageviews, page-leave events and session recording are all explicitly disabled,
and its only other traffic is the identity bookkeeping described under `auth`.

<!-- generated:telemetry-events -->

<!-- Generated from src-tauri/telemetry-events.toml — do not edit. Run `bun run telemetry:gen` after editing that file. -->

### app

#### `app_started`

The launch and active-device signal: how many installs run, and how many are new. **Sent when:** Atlas launches. **By:** Rust.

| Property           | Type                 | What it holds                                                                 |
| ------------------ | -------------------- | ----------------------------------------------------------------------------- |
| `is_first_launch`  | boolean              | Whether this launch minted the device id, so a first launch on this machine.  |
| `device_id_source` | `random` / `adopted` | Whether the device id was freshly minted or adopted from a pre-0.2.4 install. |

#### `rust_panic`

Where the Rust side crashes, so a panic that recurs across installs is found and fixed. **Sent when:** A Rust panic, queued without blocking the panic hook. **By:** Rust.

| Property   | Type   | What it holds                                                                                                               |
| ---------- | ------ | --------------------------------------------------------------------------------------------------------------------------- |
| `location` | string | Where it panicked, cut to the crate and its own path (crate/src/file.rs:line); never the path of the machine that built it. |
| `message`  | string | The panic message, redacted of quoted values, file names, paths, URLs and emails, at most 160 characters.                   |

### auth

#### `$identify`

Attributes the device's usage to the Atlas account, merging the device person into it on first sign-in. **Sent when:** Sign-in, or when the signed-in account's details change. **By:** Rust.

| Property            | Type             | What it holds                                                                        |
| ------------------- | ---------------- | ------------------------------------------------------------------------------------ |
| `$anon_distinct_id` | string, optional | The device id, on the first sign-in's merge only.                                    |
| `$set`              | object, optional | Person properties: email, name, atlas_account, atlas_org_count, atlas_active_org_id. |
| `$set_once`         | object           | atlas_device_id, the device this account first signed in on.                         |

The renderer's crash reporter keeps its own identity, so it sends a `$identify` of its own (through `posthog-js`) carrying `email`, `name`, `atlas_account` and `atlas_active_org_id`. Both follow the same two toggles: nothing while "Share usage data" is off, and none at all while "Link usage data to my account" is off. `atlas_active_org_id` is the server's id for the active synced Organization (it is already server-side), not the local id that groups events. Rust's `$identify` is idempotent — sent when something changed, not on every relaunch — and switching directly from one account to another never carries `$anon_distinct_id`: merging two accounts is irreversible in PostHog.

#### `$groupidentify`

Names a synced Organization's PostHog group, so usage can be read per tenant. **Sent when:** A synced Organization becomes active (switch, sign-in, or Turn on sync). **By:** Rust.

| Property      | Type           | What it holds                                                                    |
| ------------- | -------------- | -------------------------------------------------------------------------------- |
| `$group_type` | `organisation` | Always organisation, the only group type Atlas uses.                             |
| `$group_key`  | string         | The Organization's local id: a random UUID this install minted.                  |
| `$group_set`  | object         | The synced Organization's server-side name, the user's role in it, and its kind. |

Never sent for a local-only org, from either side: there is nothing about it we are willing to describe.

#### `auth_signed_in`

Sign-in completions, the end of the account funnel that auth_sign_in_failed measures the losses of. **Sent when:** A device-authorization grant completes. **By:** Rust.

| Property         | Type    | What it holds                                           |
| ---------------- | ------- | ------------------------------------------------------- |
| `org_count`      | integer | How many server Organizations the account belongs to.   |
| `has_active_org` | boolean | Whether the sign-in landed with an active Organization. |

#### `auth_signed_out`

Deliberate sign-outs. A session the server ended (expiry or revocation) sends nothing, so this counts one thing only. **Sent when:** The user signs out from the account menu. **By:** Rust.

| Property      | Type    | What it holds                                                |
| ------------- | ------- | ------------------------------------------------------------ |
| `had_account` | boolean | Whether an account was attributed at the moment of sign-out. |

#### `auth_sign_in_failed`

Where the sign-in funnel loses people: denied or expired in the browser, cancelled, or unable to start. **Sent when:** A sign-in did not complete. **By:** Rust.

| Property | Type                                                | What it holds                                                            |
| -------- | --------------------------------------------------- | ------------------------------------------------------------------------ |
| `reason` | `denied` / `expired` / `cancelled` / `start_failed` | Why it stopped. Never the error text, which carries the transport error. |

### organisations

#### `local_org_created`

Local Organizations, which the server cannot see. A cloud one is the server's own org_created, so the desktop never counts it twice. **Sent when:** A local-only Organization is created. **By:** Rust.

No properties beyond the common ones.

#### `org_sync_enabled`

Local Organizations converted to cloud ones: the server sees an org_created, this says it was a conversion. **Sent when:** Turn on sync links a local Organization to the server. **By:** Rust.

No properties beyond the common ones.

### chat

#### `agent_turn_started`

Turns started, by agent: the core usage measure, joined to its completion by session_ref and turn_seq. **Sent when:** A turn begins. **By:** Rust.

| Property       | Type             | What it holds                                                                                 |
| -------------- | ---------------- | --------------------------------------------------------------------------------------------- |
| `agent_family` | `acp` / `native` | Whether the turn ran on an ACP agent or the native agent.                                     |
| `plugin_id`    | string           | The real agent: claude-code-ts, codex, atlas-agent, or another registry id.                   |
| `session_ref`  | string           | A salted per-launch digest of the session, joining start to completion. Never the session id. |
| `turn_seq`     | integer          | The turn's sequence number within its session.                                                |

`session_ref` is a salted, non-reversible 16-character digest that joins a start to its completion — never the agent's real session id, which for Claude Code appears in on-disk transcript paths. The salt is minted per launch and never persisted.

#### `agent_turn_completed`

What a turn did and how it ended: outcome, tools, files touched, tokens and cost, and the session's shape. **Sent when:** A turn ends, however it ends. **By:** Rust.

| Property                   | Type                                                                  | What it holds                                                                                         |
| -------------------------- | --------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------- |
| `agent_family`             | `acp` / `native`                                                      | As on agent_turn_started.                                                                             |
| `plugin_id`                | string                                                                | As on agent_turn_started.                                                                             |
| `session_ref`              | string                                                                | As on agent_turn_started: joins the completion to its start.                                          |
| `turn_seq`                 | integer                                                               | As on agent_turn_started.                                                                             |
| `outcome`                  | `finished` / `failed` / `disconnected`                                | How the turn ended: normally, with an error, or with the agent process gone.                          |
| `stop_reason`              | string, optional                                                      | The agent's stop reason (end_turn, cancelled, max_tokens and so on), on finished turns only.          |
| `error_kind`               | `auth` / `transient` / `fatal` / `process_dead` / `unknown`, optional | The failure class, on failed turns only.                                                              |
| `error_summary`            | string, optional                                                      | The error, redacted and at most 160 characters, on failed and disconnected turns only.                |
| `duration_ms`              | integer                                                               | Wall-clock time from the turn's start to its end.                                                     |
| `tool_call_count`          | integer                                                               | Distinct tool calls the turn made.                                                                    |
| `tool_calls_completed`     | integer                                                               | Tool calls that completed.                                                                            |
| `tool_calls_failed`        | integer                                                               | Tool calls that failed.                                                                               |
| `distinct_tool_count`      | integer                                                               | Distinct normalized tool names used.                                                                  |
| `tool_names`               | string-list                                                           | Normalized tool names; any MCP tool collapses to mcp, so no server or tool name of the user's leaves. |
| `tool_kinds`               | count-map                                                             | A count per tool kind: read, edit, execute, search, fetch and so on.                                  |
| `files_read`               | integer                                                               | Distinct files read, counted from salted in-memory digests that never leave.                          |
| `files_written`            | integer                                                               | Distinct files written, counted the same way.                                                         |
| `file_extensions`          | count-map                                                             | A count per file extension (rs, ts). Never a name, stem or directory; a dotfile reports none.         |
| `lines_added`              | integer                                                               | Lines added by the turn's edits.                                                                      |
| `lines_removed`            | integer                                                               | Lines removed by the turn's edits.                                                                    |
| `token_source`             | `usage` / `context` / `none`                                          | Which token signal the agent gave: a usage split, only a context-window gauge, or nothing.            |
| `turn_input_tokens`        | integer, optional                                                     | Input tokens this turn used, when token_source is usage.                                              |
| `turn_output_tokens`       | integer, optional                                                     | Output tokens this turn used, when token_source is usage.                                             |
| `turn_cost_usd`            | number, optional                                                      | This turn's cost in USD, when the agent reports one in USD.                                           |
| `context_used`             | integer, optional                                                     | Context-window tokens in use at the end, when token_source is context.                                |
| `context_size`             | integer, optional                                                     | The context window's size, when token_source is context.                                              |
| `context_pct`              | number, optional                                                      | context_used as a rounded percentage of context_size.                                                 |
| `permission_requests`      | integer                                                               | Permission prompts the turn raised.                                                                   |
| `permissions_resolved`     | integer                                                               | Permission prompts answered, from the desktop or a remote-control room.                               |
| `permissions_denied`       | integer                                                               | Prompts answered on the desktop with a reject option. A remote-control answer is not classified.      |
| `retries`                  | integer                                                               | Retries the agent reported.                                                                           |
| `compactions`              | integer                                                               | Context compactions during the turn.                                                                  |
| `compression_saved_tokens` | integer, optional                                                     | Tokens compression saved, when any.                                                                   |
| `assistant_messages`       | integer                                                               | Assistant messages the turn produced (counted, never sent).                                           |
| `plan_updates`             | integer                                                               | Plan updates during the turn.                                                                         |
| `mode_changes`             | integer                                                               | Mode changes during the turn.                                                                         |
| `model_id`                 | string, optional                                                      | The model the agent reported using, as the agent names it.                                            |

Note what these do not carry: no prompt, no response, no file path, no tool argument, no tool output, no project or repository, no diff. Token keys are absent rather than zero when unknown, and `turn_cost_usd` is only ever a USD amount: a cost an agent reports in another currency is left out, not converted.

### agents

#### `agent_start_timed_out`

Start stalls, by agent and the start step that stalled, so a hang is reported with its phase. **Sent when:** An agent did not start within its timeout. **By:** Rust.

| Property   | Type    | What it holds                                                      |
| ---------- | ------- | ------------------------------------------------------------------ |
| `agent_id` | string  | The registry's id for the agent (claude-acp, codex), never a path. |
| `phase`    | string  | The start step that timed out: initialize, session/new, connect.   |
| `after_s`  | integer | Seconds waited before giving up.                                   |

#### `agent_start_failed`

Start failures by agent and kind: crashed on launch, unsupported, or another error. **Sent when:** An agent failed to start any way other than a timeout. **By:** Rust.

| Property        | Type                                             | What it holds                                                                                  |
| --------------- | ------------------------------------------------ | ---------------------------------------------------------------------------------------------- |
| `agent_id`      | string                                           | The registry's id for the agent, never a path.                                                 |
| `error_kind`    | `exited` / `unsupported` / `timed_out` / `other` | How it failed. timed_out is never sent in practice: agent_start_timed_out takes it first.      |
| `exit_status`   | integer, optional                                | The process's exit status, for exited only. Never its stderr, which is the agent's raw output. |
| `error_summary` | string, optional                                 | The error, redacted and at most 160 characters, for unsupported and other only.                |
| `phase`         | string, optional                                 | The start step, for timed_out only.                                                            |

#### `acp_agent_installed`

Installs per agent: the source of the marketplace's download trend charts. **Sent when:** An ACP agent is installed from the registry, or a detected copy is adopted. **By:** Rust.

| Property   | Type                 | What it holds                                                                 |
| ---------- | -------------------- | ----------------------------------------------------------------------------- |
| `agent_id` | string               | The registry's id for the agent, never a path.                                |
| `from`     | `detected`, optional | detected when adopting a copy already on disk; absent for a registry install. |

#### `acp_agent_uninstalled`

Uninstalls per agent, read against installs as churn. **Sent when:** An ACP agent is uninstalled. **By:** Rust.

| Property   | Type   | What it holds                                  |
| ---------- | ------ | ---------------------------------------------- |
| `agent_id` | string | The registry's id for the agent, never a path. |

### artifacts

#### `model_chat_sent`

BYOK chat use by provider and model, with its token counts. **Sent when:** A direct model chat (bring-your-own-key) completes. **By:** Rust.

| Property        | Type    | What it holds                                                                         |
| --------------- | ------- | ------------------------------------------------------------------------------------- |
| `provider`      | string  | The provider id from Atlas's own provider list (openai, anthropic, gemini and so on). |
| `model`         | string  | The model id the provider was asked for.                                              |
| `input_tokens`  | integer | Input tokens the provider reported.                                                   |
| `output_tokens` | integer | Output tokens the provider reported.                                                  |

#### `artifact_comment_posted`

Collaboration on shared artifacts: how often people discuss what an agent produced. **Sent when:** A comment is posted on a shared artifact. **By:** Rust.

No properties beyond the common ones.

### skills

#### `skill_enabled`

Skill adoption: how often a skill is switched on, and for which agent. **Sent when:** A skill is switched on for an agent. **By:** Rust.

| Property | Type   | What it holds                                                  |
| -------- | ------ | -------------------------------------------------------------- |
| `agent`  | string | The agent the skill was switched on for, by Atlas's id for it. |

None of the skill and pack events names the skill, the pack, or the repository it came from: a project skill's name is the user's own text, and a pack's owner/repo is a repository name. Not even a hash of the name is sent, since a hash of a short name can be guessed back.

#### `skill_disabled`

Skill removals per agent, read against skill_enabled. **Sent when:** A skill is switched off for an agent. **By:** Rust.

| Property | Type   | What it holds                                                   |
| -------- | ------ | --------------------------------------------------------------- |
| `agent`  | string | The agent the skill was switched off for, by Atlas's id for it. |

#### `skill_deleted`

Skill deletions, global or per project. **Sent when:** A skill is deleted. **By:** Rust.

| Property | Type                 | What it holds                                               |
| -------- | -------------------- | ----------------------------------------------------------- |
| `scope`  | `global` / `project` | Whether the skill lived in the global library or a project. |

### packs

#### `pack_installed`

Pack installs and their size, without naming the pack. **Sent when:** A skills pack is installed. **By:** Rust.

| Property      | Type                 | What it holds                                                  |
| ------------- | -------------------- | -------------------------------------------------------------- |
| `source_kind` | `github`             | Where the pack came from, as a category; never the owner/repo. |
| `scope`       | `global` / `project` | Whether it was installed globally or into a project.           |
| `skill_count` | integer              | How many skills the pack holds.                                |

#### `skill_downloaded`

Single-skill installs from the marketplace, without naming the skill. **Sent when:** A single skill is installed from the registry. **By:** Rust.

| Property      | Type                 | What it holds                                                   |
| ------------- | -------------------- | --------------------------------------------------------------- |
| `source_kind` | `github`             | Where the skill came from, as a category; never the owner/repo. |
| `scope`       | `global` / `project` | Whether it was installed globally or into a project.            |

### tips

#### `first_run_completed`

First-run completion and the editor preset people arrive from. **Sent when:** First run's keymap question is answered (Escape included). **By:** Rust.

| Property | Type   | What it holds                                           |
| -------- | ------ | ------------------------------------------------------- |
| `keymap` | string | The editor preset chosen, atlas, or later when put off. |

The ids in the onboarding events are Atlas's own names for its tips and steps, fixed in the app. Nothing the user typed, and nothing about the project, rides along: run-session says a message was sent, never what it said, and checkpoint says a commit was linked, never which one.

#### `tip_shown`

Tip exposure, the denominator for tip_done and tip_dismissed. **Sent when:** A Tip appears. **By:** Rust.

| Property | Type   | What it holds                 |
| -------- | ------ | ----------------------------- |
| `tip_id` | string | Atlas's fixed id for the tip. |

#### `tip_done`

Tips that did their job: the user took the action the tip pointed at. **Sent when:** A Tip is closed from its own button, or the star prompt's Star on GitHub is pressed. **By:** Rust.

| Property | Type   | What it holds                 |
| -------- | ------ | ----------------------------- |
| `tip_id` | string | Atlas's fixed id for the tip. |

#### `tip_dismissed`

Tips people waved away: a tip with a high rate is in the way. **Sent when:** A Tip or the star prompt is closed any other way (Escape, a click outside, Dismiss, close). **By:** Rust.

| Property | Type   | What it holds                 |
| -------- | ------ | ----------------------------- |
| `tip_id` | string | Atlas's fixed id for the tip. |

#### `get_started_item_done`

Activation: which Get started steps new users reach. **Sent when:** A Get started step happens for the first time. **By:** Rust.

| Property | Type                                         | What it holds           |
| -------- | -------------------------------------------- | ----------------------- |
| `item`   | `add-project` / `run-session` / `checkpoint` | The step that happened. |

#### `get_started_dismissed`

How far people got through Get started before closing it. **Sent when:** Get started is closed. **By:** Rust.

| Property     | Type    | What it holds                    |
| ------------ | ------- | -------------------------------- |
| `items_done` | integer | How many of its steps were done. |

### feedback

#### `feedback_submitted`

The bug reports and requests people send, as they wrote them. **Sent when:** The user presses Send in the feedback panel. **By:** Rust.

| Property               | Type             | What it holds                                                                  |
| ---------------------- | ---------------- | ------------------------------------------------------------------------------ |
| `category`             | string           | The category picked in the panel.                                              |
| `message`              | string           | The message, verbatim and unredacted, up to the panel's limit.                 |
| `anonymous`            | boolean          | Whether it was sent without the account.                                       |
| `has_screenshot`       | boolean          | Whether a screenshot was attached.                                             |
| `screenshot_bytes`     | integer          | The attached screenshot's size, 0 when none.                                   |
| `screenshot_dropped`   | boolean          | Whether the screenshot was too large to send and was left out.                 |
| `screenshot_b64`       | string, optional | The downscaled screenshot the user attached and previewed, base64.             |
| `screenshot_mime_type` | string, optional | The screenshot's image type, with screenshot_b64.                              |
| `source`               | string, optional | Where the panel was opened from, by Atlas's fixed name for it.                 |
| `active_tab`           | string, optional | The kind of tab in front when it was sent, by tab type.                        |
| `account_id`           | string, optional | The Atlas account id, signed in and not anonymous only.                        |
| `account_email`        | string, optional | The account's email, signed in and not anonymous only, so we can reply.        |
| `active_org_id`        | string, optional | The server id of the active Organization, signed in and not anonymous only.    |
| `telemetry_opt_in`     | boolean          | Whether Share usage data was on, so the consent state travels with the report. |

Feedback is the one thing here that is not redacted — the message is sent exactly as typed, because a bug report with the paths stripped out is not a bug report. A screenshot is attached only if the user attaches one; it is downscaled before sending, and dropped if it is still too large (the words go regardless). It is not consent-gated: see "The two things that are not consent-gated".

### telemetry

#### `telemetry_opt_in`

Consent changes: an install switching Share usage data on. **Sent when:** Share usage data is switched on. **By:** Rust.

No properties beyond the common ones.

#### `telemetry_opt_out`

Consent changes, off. Sent while telemetry is still on, so nothing is transmitted after it. **Sent when:** Share usage data is switched off. **By:** Rust.

No properties beyond the common ones.

Events captured before it and not yet sent are dropped, not flushed.

#### `$exception`

Renderer crashes, by kind and by which part of the window failed. **Sent when:** A React render error, an uncaught window.onerror, or an unhandled promise rejection. **By:** posthog-js.

| Property          | Type                                                                                        | What it holds                                                                              |
| ----------------- | ------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------ |
| `type`            | `react_error_boundary` / `react_render_boundary` / `uncaught_error` / `unhandled_rejection` | Which handler caught it.                                                                   |
| `source`          | string, optional                                                                            | The window handler's name, for uncaught errors and rejections.                             |
| `component_stack` | string, optional                                                                            | React's component stack, truncated: component names, never content.                        |
| `boundary`        | string, optional                                                                            | For react_render_boundary: the fixed name of the part that failed, such as transcript-row. |

A short list of known-benign, non-actionable errors is dropped before it reaches PostHog. A JavaScript stack trace can contain bundled file names; it does not contain the user's files, project path, or content. The renderer scrubber removes Unix paths, Windows drive paths and UNC share paths from messages and stacks.

### updater

#### `update_failed`

Update failures that would otherwise reach only the log: an install stuck on an old version. **Sent when:** A background update download, verify or stage failed (macOS, Windows). **By:** Rust.

| Property         | Type   | What it holds                                                        |
| ---------------- | ------ | -------------------------------------------------------------------- |
| `target_version` | string | The version Atlas was trying to install.                             |
| `error_summary`  | string | The error, redacted of paths and file names, at most 160 characters. |

### layout

Also the measure of `canvas`, `editor-notion`, `log`, `media`, `notebook`, `pdf`, `svg`, `unsupported`.

#### `surface_opened`

Which surfaces people use: one count per tab type, and the only measure of the viewers that do nothing but open. **Sent when:** A tab of any kind is opened. **By:** UI, through Rust.

| Property  | Type                                                                                                                                                                                                                                                                                                                                                                                                   | What it holds                                                           |
| --------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------- |
| `surface` | `chat` / `canvas` / `tasks` / `editor` / `files` / `knowledge` / `knowledge-graph` / `memory` / `terminal` / `diff` / `commit` / `session-changes` / `pull-request` / `pull-requests` / `session-pull-requests` / `source-control` / `log` / `media` / `svg` / `pdf` / `notebook` / `unsupported` / `usage` / `artifacts` / `inbox` / `agent` / `agent-panel` / `comms-draft` / `spaces` / `team-chat` | The tab type, from Atlas's tab registry. Never its title, file or data. |

### editor

#### `editor_file_saved`

Hands-on editing in Atlas, by language: how much of the work is done here rather than by an agent. **Sent when:** A file is saved from the editor. **By:** UI, through Rust.

| Property    | Type             | What it holds                                                                                     |
| ----------- | ---------------- | ------------------------------------------------------------------------------------------------- |
| `extension` | string, optional | The file's extension (rs, ts), the same rule as file_extensions: never a name, stem or directory. |

### explorer

#### `explorer_file_action`

File management done in Atlas's explorer, by action. **Sent when:** A file or folder is created, renamed, moved, duplicated, copied or deleted from the file explorer. **By:** UI, through Rust.

| Property | Type                                                                               | What it holds                                 |
| -------- | ---------------------------------------------------------------------------------- | --------------------------------------------- |
| `action` | `create_file` / `create_dir` / `rename` / `move` / `duplicate` / `copy` / `delete` | What was done. Never the file's name or path. |

### terminal

#### `terminal_opened`

Terminal use. Nothing typed into it or printed by it is ever sent. **Sent when:** A terminal is created. **By:** Rust.

No properties beyond the common ones.

### git

Also the measure of `session-context`.

#### `git_commit_created`

Commits made in Atlas: how much of the ship step happens here. **Sent when:** A commit is made from Atlas's source control. **By:** Rust.

No properties beyond the common ones.

#### `git_pushed`

Pushes from Atlas, from source control or a session's branch controls. **Sent when:** A branch is pushed from Atlas. **By:** Rust.

No properties beyond the common ones.

#### `git_branch_switched`

Branch switches made in Atlas. **Sent when:** A branch is checked out from Atlas. **By:** Rust.

No properties beyond the common ones.

### github

#### `github_repo_cloned`

Projects started by cloning from GitHub. Never the repository's name. **Sent when:** A GitHub repository is cloned from Atlas. **By:** Rust.

No properties beyond the common ones.

### pull-requests

#### `pull_request_created`

Pull requests opened from Atlas, draft or ready. **Sent when:** A pull request is opened from Atlas. **By:** Rust.

| Property | Type    | What it holds                     |
| -------- | ------- | --------------------------------- |
| `draft`  | boolean | Whether it was opened as a draft. |

#### `pull_request_action`

What people do to pull requests in Atlas, by action. **Sent when:** A pull request is merged, closed, reopened or otherwise acted on from Atlas. **By:** Rust.

| Property | Type                                                                                                                                                               | What it holds     |
| -------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------- |
| `action` | `merge` / `ready` / `draft` / `close` / `reopen` / `delete-branch` / `update-branch` / `enable-auto-merge` / `disable-auto-merge` / `revert` / `approve-workflows` | The action taken. |

### capture

#### `capture_toggled`

Adoption of checkpoint capture, which links commits to the sessions that made them. **Sent when:** Checkpoint capture is switched on or off for a project. **By:** Rust.

| Property  | Type    | What it holds               |
| --------- | ------- | --------------------------- |
| `enabled` | boolean | Whether it was switched on. |

### knowledge

#### `knowledge_imported`

People bringing their own material into knowledge. Never what was imported. **Sent when:** Files are imported into a project's knowledge base. **By:** Rust.

No properties beyond the common ones.

### memory

#### `memory_dream_reviewed`

Whether memory consolidation proposals are worth accepting. **Sent when:** A memory dream's proposed changes are accepted or dismissed. **By:** Rust.

| Property   | Type                     | What it holds          |
| ---------- | ------------------------ | ---------------------- |
| `decision` | `accepted` / `dismissed` | What the user decided. |

### comms

#### `comms_message_sent`

Team chat use. Never the message, the channel or who it went to. **Sent when:** A team-chat message is sent. **By:** Rust.

No properties beyond the common ones.

### org-agent

#### `org_agent_message_sent`

Use of the organisation agent. Never the message. **Sent when:** A message is sent to the organisation agent. **By:** Rust.

No properties beyond the common ones.

### org-actions

#### `outward_action_decided`

How often people let an agent act toward another person in their name. **Sent when:** An outward action's approval card is approved or denied. **By:** UI, through Rust.

| Property   | Type                  | What it holds          |
| ---------- | --------------------- | ---------------------- |
| `decision` | `approved` / `denied` | What the user decided. |

### spaces

#### `spaces_connected`

Use of Spaces: a conversation's shared Space opened from the desktop. **Sent when:** Spaces connects. **By:** Rust.

No properties beyond the common ones.

### inbox

#### `inbox_item_read`

Whether the inbox is read, and how much of it. **Sent when:** An inbox item is marked read. **By:** Rust.

No properties beyond the common ones.

### security

#### `security_finding_dismissed`

The security agent's false-positive rate, from the user's side. **Sent when:** A security finding is marked not useful. **By:** Rust.

No properties beyond the common ones.

### usage

#### `usage_exported`

Whether people take their usage numbers out of Atlas. **Sent when:** The usage dashboard is exported. **By:** Rust.

No properties beyond the common ones.

### settings

#### `settings_changed`

Which settings people change, so defaults can follow what people pick. **Sent when:** Settings are changed and saved from Atlas. **By:** Rust.

| Property | Type        | What it holds                                                           |
| -------- | ----------- | ----------------------------------------------------------------------- |
| `keys`   | string-list | The setting keys changed, by their fixed registry names. Never a value. |

### theme

#### `theme_imported`

Theme imports. Never the theme or its source. **Sent when:** A theme import is committed. **By:** Rust.

No properties beyond the common ones.

### icon-theme

#### `icon_theme_installed`

Icon theme installs. Never the theme. **Sent when:** An icon theme is installed. **By:** Rust.

No properties beyond the common ones.

### keybindings

#### `keybindings_saved`

How many people customise keybindings. **Sent when:** Custom keybindings are saved. **By:** Rust.

No properties beyond the common ones.

### external-editor

#### `external_editor_opened`

Which external editors people hand off to. **Sent when:** A file or project is opened in an external editor. **By:** Rust.

| Property | Type   | What it holds                                                            |
| -------- | ------ | ------------------------------------------------------------------------ |
| `editor` | string | Atlas's id for the editor (vscode, cursor, zed and so on), never a path. |

### sidebar

#### `session_organised`

How people manage a long list of sessions. **Sent when:** A session is pinned, snoozed, renamed or settled from the session list. **By:** Rust.

| Property | Type                                                                       | What it holds                            |
| -------- | -------------------------------------------------------------------------- | ---------------------------------------- |
| `action` | `pin` / `unpin` / `snooze` / `unsnooze` / `rename` / `settle` / `unsettle` | What was done. Never the session's name. |

### command-palette

Also the measure of `file-picker`.

#### `command_palette_opened`

Keyboard-first navigation: how often each mode is used. **Sent when:** The ⌘K command palette or ⌘P file search opens. **By:** UI, through Rust.

| Property | Type                 | What it holds            |
| -------- | -------------------- | ------------------------ |
| `mode`   | `commands` / `files` | ⌘K commands or ⌘P files. |

### mentions

#### `mention_inserted`

What people attach to prompts, by kind. **Sent when:** An @-mention is inserted into the composer. **By:** UI, through Rust.

| Property | Type   | What it holds                                                                                     |
| -------- | ------ | ------------------------------------------------------------------------------------------------- |
| `kind`   | string | The mention's kind (file, folder, session and so on), by Atlas's fixed name. Never what it names. |

### hint-nav

#### `hint_nav_activated`

Use of keyboard hint navigation. **Sent when:** Hint mode opens. **By:** UI, through Rust.

No properties beyond the common ones.

### ask-agent

#### `ask_agent_sent`

How often people hand a piece of work to an agent from where they are. **Sent when:** The ask box sends its question, or drafts it into the composer. **By:** UI, through Rust.

| Property | Type             | What it holds                                                        |
| -------- | ---------------- | -------------------------------------------------------------------- |
| `mode`   | `send` / `draft` | Sent to a session, or drafted into the composer. Never the question. |

### projects

#### `project_added`

Projects added, beyond Get started's first. Never the project's name or path. **Sent when:** A project is added to Atlas. **By:** UI, through Rust.

No properties beyond the common ones.

### ui-actions

#### `ui_action_performed`

Which UI tools agents use to act on the window for the user. **Sent when:** An agent's UI action is carried out in the window (a refused one is not counted). **By:** UI, through Rust.

| Property | Type                                                                                        | What it holds                                  |
| -------- | ------------------------------------------------------------------------------------------- | ---------------------------------------------- |
| `tool`   | `ui_state` / `ui_open` / `ui_focus` / `ui_close` / `ui_command` / `ui_chat` / `ui_terminal` | The UI tool's fixed name. Never its arguments. |

### menu

#### `menu_item_used`

Which menu items people reach for. **Sent when:** An item in the app menu bar is chosen. **By:** UI, through Rust.

| Property | Type   | What it holds                                                                           |
| -------- | ------ | --------------------------------------------------------------------------------------- |
| `item`   | string | The item's fixed id: a keybinding action id or a menu command id, never anything typed. |

### notifications

#### `notification_opened`

Whether notifications bring people back, by what they point at. **Sent when:** A notification is clicked through to what it was about. **By:** UI, through Rust.

| Property | Type                                                                                                                                                                             | What it holds                                                  |
| -------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------- |
| `target` | `terminal` / `session` / `atlas-sign-in` / `agent-sign-in` / `chat-conversation` / `app-update` / `settings` / `git-panel` / `config-file` / `pull-request` / `timeline-session` | The kind of thing the notification points at, never which one. |

<!-- /generated:telemetry-events -->

---

## Never collected

None of the following leaves your machine as telemetry, with or without consent:

- **Prompts and responses.** No message you write to an agent, and nothing it writes back.
- **Code.** No file contents, no diffs, no patches, no repository names or remotes.
- **Paths.** No absolute or relative file paths, no project or directory names, no file
  names. Turn analytics count _distinct files_ using salted in-memory digests that are
  never transmitted, and report the file **extension** only (`rs`, `ts`) — never the
  name, the stem, or the directory. A dotfile like `.env` reports no extension at all.
  Free-text fields (`message`, `error_summary`) run through a redactor that strips
  path-like, URL-like, and email-like tokens.
- **Tool arguments and tool output.** Counted and classified, never transmitted.
- **Knowledge, notes, canvases, chat history, memory.** None of it, in any form.
- **API keys and credentials.** No provider keys, no Atlas session token, no access JWT,
  no device code. These are never logged either.
- **Terminal input or output.**
- **Your avatar path**, which is an absolute local path.
- **Keystrokes, screenshots, or session recordings** — except a screenshot you
  deliberately attach to feedback, which you can preview and remove before sending.

---

## The two things that are not consent-gated

**1. The auto-update check.** It queries PostHog's remote-config endpoint for the
latest version and download URL, carrying the device id and the common properties. It
is deliberately independent of the telemetry toggle, because an app that stops
learning about security updates when you decline analytics is a worse deal than the
one you thought you were making. It is not analytics and captures no event. It is
gated by its own setting: **Settings → Updates → "Automatic updates"**.

**2. Feedback you submit.** The feedback panel sends even when "Share usage data" is
off, because a button labeled "Send" that silently discards your bug report is worse
than the send itself. The panel says so on screen when the toggle is off, and every
submission carries `telemetry_opt_in` so its consent state travels with it. It never
sends anything you did not type or attach.

An inert build makes neither request.

**Not telemetry, but it leaves your machine: commit avatars.** The git views show a
commit author's GitHub avatar. For a repository with a GitHub remote, Atlas asks your
own GitHub CLI (`gh`, signed in as you) which accounts the repository's authors are,
then loads those images from `avatars.githubusercontent.com`, which sees your IP. No
email or hash of one is sent anywhere else: an author GitHub doesn't know is shown as
initials. (Through 0.5.x such an author's avatar was looked up on Gravatar, which
received a hash of the author's email; that fallback is gone.)

---

## Deleting your data

Every event is attributed to either your device id or your Atlas account id. Ask us to
delete either person and everything attributed to it goes with it — open an issue or
use the feedback panel. Deleting `device.json` gives you a fresh anonymous identity
locally, but does not remove what was already sent.

---

## Self-hosting and opting out entirely

The PostHog key and host resolve in this order, first match winning:

1. `ATLAS_POSTHOG_KEY` / `POSTHOG_KEY` (+ `ATLAS_POSTHOG_HOST` / `POSTHOG_HOST`) from
   the explicit process environment
2. `<app_config_dir>/telemetry.json` — `{ "key": "...", "host": "..." }`
3. A compile-time key baked into official release builds
4. Nothing — the client is permanently inert and makes no network calls

The build and development wrapper reads the checkout’s `.env`. Installed Atlas
reads the process environment and per-install configuration at runtime.

Point rungs 1 or 2 at your own PostHog project to keep your organization's data in
your own instance. Build from source without a key to have no telemetry path at all.

Engine diagnostic events carry tool argument/output byte counts and line counts,
without raw tool arguments, results, or failure text. Routine stream diagnostics
use DEBUG/TRACE levels. Panic reports use the bounded background queue and may be
lost if the process exits before it flushes; the panic hook performs no network I/O.
The engine's MCP span fields use the same names when declared and recorded, so
local diagnostics retain their bounded error codes and allowlisted result metadata.
The removed upstream analytics uploader remains disabled, including for subagent
session events that contain thread lineage.
