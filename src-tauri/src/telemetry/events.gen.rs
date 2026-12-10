// Generated from src-tauri/telemetry-events.toml — do not edit. Run `bun run telemetry:gen` after editing that file.
//
// Every event Atlas may send, and the properties each may carry. `include!`d
// by `telemetry/registry.rs`, which defines the types.

// Laid out by the generator, not rustfmt, so a formatter pass (the
// pre-commit hook's) never makes the file disagree with its source.
#[rustfmt::skip]
pub(crate) static EVENTS: &[EventDef] = &[
    EventDef {
        name: "app_started",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "is_first_launch",
                ty: PropertyType::Boolean,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "device_id_source",
                ty: PropertyType::String,
                values: &["random", "adopted"],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "rust_panic",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "location",
                ty: PropertyType::String,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "message",
                ty: PropertyType::String,
                values: &[],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "$identify",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "$anon_distinct_id",
                ty: PropertyType::String,
                values: &[],
                optional: true,
            },
            PropertyDef {
                name: "$set",
                ty: PropertyType::Object,
                values: &[],
                optional: true,
            },
            PropertyDef {
                name: "$set_once",
                ty: PropertyType::Object,
                values: &[],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "$groupidentify",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "$group_type",
                ty: PropertyType::String,
                values: &["organisation"],
                optional: false,
            },
            PropertyDef {
                name: "$group_key",
                ty: PropertyType::String,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "$group_set",
                ty: PropertyType::Object,
                values: &[],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "auth_signed_in",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "org_count",
                ty: PropertyType::Integer,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "has_active_org",
                ty: PropertyType::Boolean,
                values: &[],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "auth_signed_out",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "had_account",
                ty: PropertyType::Boolean,
                values: &[],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "auth_sign_in_failed",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "reason",
                ty: PropertyType::String,
                values: &["denied", "expired", "cancelled", "start_failed"],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "local_org_created",
        sender: Sender::Rust,
        properties: &[],
    },
    EventDef {
        name: "org_sync_enabled",
        sender: Sender::Rust,
        properties: &[],
    },
    EventDef {
        name: "agent_turn_started",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "agent_family",
                ty: PropertyType::String,
                values: &["acp", "native"],
                optional: false,
            },
            PropertyDef {
                name: "plugin_id",
                ty: PropertyType::String,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "session_ref",
                ty: PropertyType::String,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "turn_seq",
                ty: PropertyType::Integer,
                values: &[],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "agent_turn_completed",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "agent_family",
                ty: PropertyType::String,
                values: &["acp", "native"],
                optional: false,
            },
            PropertyDef {
                name: "plugin_id",
                ty: PropertyType::String,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "session_ref",
                ty: PropertyType::String,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "turn_seq",
                ty: PropertyType::Integer,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "outcome",
                ty: PropertyType::String,
                values: &["finished", "failed", "disconnected"],
                optional: false,
            },
            PropertyDef {
                name: "stop_reason",
                ty: PropertyType::String,
                values: &[],
                optional: true,
            },
            PropertyDef {
                name: "error_kind",
                ty: PropertyType::String,
                values: &["auth", "transient", "fatal", "process_dead", "unknown"],
                optional: true,
            },
            PropertyDef {
                name: "error_summary",
                ty: PropertyType::String,
                values: &[],
                optional: true,
            },
            PropertyDef {
                name: "duration_ms",
                ty: PropertyType::Integer,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "tool_call_count",
                ty: PropertyType::Integer,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "tool_calls_completed",
                ty: PropertyType::Integer,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "tool_calls_failed",
                ty: PropertyType::Integer,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "distinct_tool_count",
                ty: PropertyType::Integer,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "tool_names",
                ty: PropertyType::StringList,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "tool_kinds",
                ty: PropertyType::CountMap,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "files_read",
                ty: PropertyType::Integer,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "files_written",
                ty: PropertyType::Integer,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "file_extensions",
                ty: PropertyType::CountMap,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "lines_added",
                ty: PropertyType::Integer,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "lines_removed",
                ty: PropertyType::Integer,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "token_source",
                ty: PropertyType::String,
                values: &["usage", "context", "none"],
                optional: false,
            },
            PropertyDef {
                name: "turn_input_tokens",
                ty: PropertyType::Integer,
                values: &[],
                optional: true,
            },
            PropertyDef {
                name: "turn_output_tokens",
                ty: PropertyType::Integer,
                values: &[],
                optional: true,
            },
            PropertyDef {
                name: "turn_cost_usd",
                ty: PropertyType::Number,
                values: &[],
                optional: true,
            },
            PropertyDef {
                name: "context_used",
                ty: PropertyType::Integer,
                values: &[],
                optional: true,
            },
            PropertyDef {
                name: "context_size",
                ty: PropertyType::Integer,
                values: &[],
                optional: true,
            },
            PropertyDef {
                name: "context_pct",
                ty: PropertyType::Number,
                values: &[],
                optional: true,
            },
            PropertyDef {
                name: "permission_requests",
                ty: PropertyType::Integer,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "permissions_resolved",
                ty: PropertyType::Integer,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "permissions_denied",
                ty: PropertyType::Integer,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "retries",
                ty: PropertyType::Integer,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "compactions",
                ty: PropertyType::Integer,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "compression_saved_tokens",
                ty: PropertyType::Integer,
                values: &[],
                optional: true,
            },
            PropertyDef {
                name: "assistant_messages",
                ty: PropertyType::Integer,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "plan_updates",
                ty: PropertyType::Integer,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "mode_changes",
                ty: PropertyType::Integer,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "model_id",
                ty: PropertyType::String,
                values: &[],
                optional: true,
            },
        ],
    },
    EventDef {
        name: "agent_start_timed_out",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "agent_id",
                ty: PropertyType::String,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "phase",
                ty: PropertyType::String,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "after_s",
                ty: PropertyType::Integer,
                values: &[],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "agent_start_failed",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "agent_id",
                ty: PropertyType::String,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "error_kind",
                ty: PropertyType::String,
                values: &["exited", "unsupported", "timed_out", "other"],
                optional: false,
            },
            PropertyDef {
                name: "exit_status",
                ty: PropertyType::Integer,
                values: &[],
                optional: true,
            },
            PropertyDef {
                name: "error_summary",
                ty: PropertyType::String,
                values: &[],
                optional: true,
            },
            PropertyDef {
                name: "phase",
                ty: PropertyType::String,
                values: &[],
                optional: true,
            },
        ],
    },
    EventDef {
        name: "acp_agent_installed",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "agent_id",
                ty: PropertyType::String,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "from",
                ty: PropertyType::String,
                values: &["detected"],
                optional: true,
            },
        ],
    },
    EventDef {
        name: "acp_agent_uninstalled",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "agent_id",
                ty: PropertyType::String,
                values: &[],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "model_chat_sent",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "provider",
                ty: PropertyType::String,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "model",
                ty: PropertyType::String,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "input_tokens",
                ty: PropertyType::Integer,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "output_tokens",
                ty: PropertyType::Integer,
                values: &[],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "artifact_comment_posted",
        sender: Sender::Rust,
        properties: &[],
    },
    EventDef {
        name: "skill_enabled",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "agent",
                ty: PropertyType::String,
                values: &[],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "skill_disabled",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "agent",
                ty: PropertyType::String,
                values: &[],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "skill_deleted",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "scope",
                ty: PropertyType::String,
                values: &["global", "project"],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "pack_installed",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "source_kind",
                ty: PropertyType::String,
                values: &["github"],
                optional: false,
            },
            PropertyDef {
                name: "scope",
                ty: PropertyType::String,
                values: &["global", "project"],
                optional: false,
            },
            PropertyDef {
                name: "skill_count",
                ty: PropertyType::Integer,
                values: &[],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "skill_downloaded",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "source_kind",
                ty: PropertyType::String,
                values: &["github"],
                optional: false,
            },
            PropertyDef {
                name: "scope",
                ty: PropertyType::String,
                values: &["global", "project"],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "first_run_completed",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "keymap",
                ty: PropertyType::String,
                values: &[],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "tip_shown",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "tip_id",
                ty: PropertyType::String,
                values: &[],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "tip_done",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "tip_id",
                ty: PropertyType::String,
                values: &[],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "tip_dismissed",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "tip_id",
                ty: PropertyType::String,
                values: &[],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "get_started_item_done",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "item",
                ty: PropertyType::String,
                values: &["add-project", "run-session", "checkpoint"],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "get_started_dismissed",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "items_done",
                ty: PropertyType::Integer,
                values: &[],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "feedback_submitted",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "category",
                ty: PropertyType::String,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "message",
                ty: PropertyType::String,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "anonymous",
                ty: PropertyType::Boolean,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "has_screenshot",
                ty: PropertyType::Boolean,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "screenshot_bytes",
                ty: PropertyType::Integer,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "screenshot_dropped",
                ty: PropertyType::Boolean,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "screenshot_b64",
                ty: PropertyType::String,
                values: &[],
                optional: true,
            },
            PropertyDef {
                name: "screenshot_mime_type",
                ty: PropertyType::String,
                values: &[],
                optional: true,
            },
            PropertyDef {
                name: "source",
                ty: PropertyType::String,
                values: &[],
                optional: true,
            },
            PropertyDef {
                name: "active_tab",
                ty: PropertyType::String,
                values: &[],
                optional: true,
            },
            PropertyDef {
                name: "account_id",
                ty: PropertyType::String,
                values: &[],
                optional: true,
            },
            PropertyDef {
                name: "account_email",
                ty: PropertyType::String,
                values: &[],
                optional: true,
            },
            PropertyDef {
                name: "active_org_id",
                ty: PropertyType::String,
                values: &[],
                optional: true,
            },
            PropertyDef {
                name: "telemetry_opt_in",
                ty: PropertyType::Boolean,
                values: &[],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "telemetry_opt_in",
        sender: Sender::Rust,
        properties: &[],
    },
    EventDef {
        name: "telemetry_opt_out",
        sender: Sender::Rust,
        properties: &[],
    },
    EventDef {
        name: "$exception",
        sender: Sender::PosthogJs,
        properties: &[
            PropertyDef {
                name: "type",
                ty: PropertyType::String,
                values: &["react_error_boundary", "react_render_boundary", "uncaught_error", "unhandled_rejection"],
                optional: false,
            },
            PropertyDef {
                name: "source",
                ty: PropertyType::String,
                values: &[],
                optional: true,
            },
            PropertyDef {
                name: "component_stack",
                ty: PropertyType::String,
                values: &[],
                optional: true,
            },
            PropertyDef {
                name: "boundary",
                ty: PropertyType::String,
                values: &[],
                optional: true,
            },
        ],
    },
    EventDef {
        name: "update_failed",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "target_version",
                ty: PropertyType::String,
                values: &[],
                optional: false,
            },
            PropertyDef {
                name: "error_summary",
                ty: PropertyType::String,
                values: &[],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "surface_opened",
        sender: Sender::Ui,
        properties: &[
            PropertyDef {
                name: "surface",
                ty: PropertyType::String,
                values: &["chat", "canvas", "tasks", "editor", "files", "knowledge", "knowledge-graph", "memory", "terminal", "diff", "commit", "session-changes", "pull-request", "pull-requests", "session-pull-requests", "source-control", "log", "media", "svg", "pdf", "notebook", "unsupported", "usage", "artifacts", "inbox", "agent", "agent-panel", "comms-draft", "spaces", "team-chat"],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "editor_file_saved",
        sender: Sender::Ui,
        properties: &[
            PropertyDef {
                name: "extension",
                ty: PropertyType::String,
                values: &[],
                optional: true,
            },
        ],
    },
    EventDef {
        name: "explorer_file_action",
        sender: Sender::Ui,
        properties: &[
            PropertyDef {
                name: "action",
                ty: PropertyType::String,
                values: &["create_file", "create_dir", "rename", "move", "duplicate", "copy", "delete"],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "terminal_opened",
        sender: Sender::Rust,
        properties: &[],
    },
    EventDef {
        name: "git_commit_created",
        sender: Sender::Rust,
        properties: &[],
    },
    EventDef {
        name: "git_pushed",
        sender: Sender::Rust,
        properties: &[],
    },
    EventDef {
        name: "git_branch_switched",
        sender: Sender::Rust,
        properties: &[],
    },
    EventDef {
        name: "github_repo_cloned",
        sender: Sender::Rust,
        properties: &[],
    },
    EventDef {
        name: "pull_request_created",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "draft",
                ty: PropertyType::Boolean,
                values: &[],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "pull_request_action",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "action",
                ty: PropertyType::String,
                values: &["merge", "ready", "draft", "close", "reopen", "delete-branch", "update-branch", "enable-auto-merge", "disable-auto-merge", "revert", "approve-workflows"],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "capture_toggled",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "enabled",
                ty: PropertyType::Boolean,
                values: &[],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "knowledge_imported",
        sender: Sender::Rust,
        properties: &[],
    },
    EventDef {
        name: "memory_dream_reviewed",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "decision",
                ty: PropertyType::String,
                values: &["accepted", "dismissed"],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "comms_message_sent",
        sender: Sender::Rust,
        properties: &[],
    },
    EventDef {
        name: "org_agent_message_sent",
        sender: Sender::Rust,
        properties: &[],
    },
    EventDef {
        name: "outward_action_decided",
        sender: Sender::Ui,
        properties: &[
            PropertyDef {
                name: "decision",
                ty: PropertyType::String,
                values: &["approved", "denied"],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "spaces_connected",
        sender: Sender::Rust,
        properties: &[],
    },
    EventDef {
        name: "inbox_item_read",
        sender: Sender::Rust,
        properties: &[],
    },
    EventDef {
        name: "security_finding_dismissed",
        sender: Sender::Rust,
        properties: &[],
    },
    EventDef {
        name: "usage_exported",
        sender: Sender::Rust,
        properties: &[],
    },
    EventDef {
        name: "settings_changed",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "keys",
                ty: PropertyType::StringList,
                values: &[],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "theme_imported",
        sender: Sender::Rust,
        properties: &[],
    },
    EventDef {
        name: "icon_theme_installed",
        sender: Sender::Rust,
        properties: &[],
    },
    EventDef {
        name: "keybindings_saved",
        sender: Sender::Rust,
        properties: &[],
    },
    EventDef {
        name: "external_editor_opened",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "editor",
                ty: PropertyType::String,
                values: &[],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "session_organised",
        sender: Sender::Rust,
        properties: &[
            PropertyDef {
                name: "action",
                ty: PropertyType::String,
                values: &["pin", "unpin", "snooze", "unsnooze", "rename", "settle", "unsettle"],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "command_palette_opened",
        sender: Sender::Ui,
        properties: &[
            PropertyDef {
                name: "mode",
                ty: PropertyType::String,
                values: &["commands", "files"],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "mention_inserted",
        sender: Sender::Ui,
        properties: &[
            PropertyDef {
                name: "kind",
                ty: PropertyType::String,
                values: &[],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "hint_nav_activated",
        sender: Sender::Ui,
        properties: &[],
    },
    EventDef {
        name: "ask_agent_sent",
        sender: Sender::Ui,
        properties: &[
            PropertyDef {
                name: "mode",
                ty: PropertyType::String,
                values: &["send", "draft"],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "project_added",
        sender: Sender::Ui,
        properties: &[],
    },
    EventDef {
        name: "ui_action_performed",
        sender: Sender::Ui,
        properties: &[
            PropertyDef {
                name: "tool",
                ty: PropertyType::String,
                values: &["ui_state", "ui_open", "ui_focus", "ui_close", "ui_command", "ui_chat", "ui_terminal"],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "menu_item_used",
        sender: Sender::Ui,
        properties: &[
            PropertyDef {
                name: "item",
                ty: PropertyType::String,
                values: &[],
                optional: false,
            },
        ],
    },
    EventDef {
        name: "notification_opened",
        sender: Sender::Ui,
        properties: &[
            PropertyDef {
                name: "target",
                ty: PropertyType::String,
                values: &["terminal", "session", "atlas-sign-in", "agent-sign-in", "chat-conversation", "app-update", "settings", "git-panel", "config-file", "pull-request", "timeline-session"],
                optional: false,
            },
        ],
    },
];
