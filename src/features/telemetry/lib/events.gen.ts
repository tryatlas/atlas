// Generated from src-tauri/telemetry-events.toml — do not edit. Run `bun run telemetry:gen` after editing that file.

/**
 * The events the frontend may send, through `track` in `./track`, and the
 * properties each carries. Rust checks every one against the same registry
 * before it leaves; anything not declared there is dropped.
 */
export interface UiEvents {
  /** Which surfaces people use: one count per tab type, and the only measure of the viewers that do nothing but open. Sent when: A tab of any kind is opened. */
  surface_opened: {
    /** The tab type, from Atlas's tab registry. Never its title, file or data. */
    surface:
      | "chat"
      | "canvas"
      | "tasks"
      | "editor"
      | "files"
      | "knowledge"
      | "knowledge-graph"
      | "memory"
      | "terminal"
      | "diff"
      | "commit"
      | "session-changes"
      | "pull-request"
      | "pull-requests"
      | "session-pull-requests"
      | "source-control"
      | "log"
      | "media"
      | "svg"
      | "pdf"
      | "notebook"
      | "unsupported"
      | "usage"
      | "artifacts"
      | "inbox"
      | "agent"
      | "agent-panel"
      | "comms-draft"
      | "spaces"
      | "team-chat";
  };
  /** Hands-on editing in Atlas, by language: how much of the work is done here rather than by an agent. Sent when: A file is saved from the editor. */
  editor_file_saved: {
    /** The file's extension (rs, ts), the same rule as file_extensions: never a name, stem or directory. */
    extension?: string;
  };
  /** File management done in Atlas's explorer, by action. Sent when: A file or folder is created, renamed, moved, duplicated, copied or deleted from the file explorer. */
  explorer_file_action: {
    /** What was done. Never the file's name or path. */
    action: "create_file" | "create_dir" | "rename" | "move" | "duplicate" | "copy" | "delete";
  };
  /** How often people let an agent act toward another person in their name. Sent when: An outward action's approval card is approved or denied. */
  outward_action_decided: {
    /** What the user decided. */
    decision: "approved" | "denied";
  };
  /** Keyboard-first navigation: how often each mode is used. Sent when: The ⌘K command palette or ⌘P file search opens. */
  command_palette_opened: {
    /** ⌘K commands or ⌘P files. */
    mode: "commands" | "files";
  };
  /** What people attach to prompts, by kind. Sent when: An @-mention is inserted into the composer. */
  mention_inserted: {
    /** The mention's kind (file, folder, session and so on), by Atlas's fixed name. Never what it names. */
    kind: string;
  };
  /** Use of keyboard hint navigation. Sent when: Hint mode opens. */
  hint_nav_activated: Record<string, never>;
  /** How often people hand a piece of work to an agent from where they are. Sent when: The ask box sends its question, or drafts it into the composer. */
  ask_agent_sent: {
    /** Sent to a session, or drafted into the composer. Never the question. */
    mode: "send" | "draft";
  };
  /** Projects added, beyond Get started's first. Never the project's name or path. Sent when: A project is added to Atlas. */
  project_added: Record<string, never>;
  /** Which UI tools agents use to act on the window for the user. Sent when: An agent's UI action is carried out in the window (a refused one is not counted). */
  ui_action_performed: {
    /** The UI tool's fixed name. Never its arguments. */
    tool:
      | "ui_state"
      | "ui_open"
      | "ui_focus"
      | "ui_close"
      | "ui_command"
      | "ui_chat"
      | "ui_terminal";
  };
  /** Which menu items people reach for. Sent when: An item in the app menu bar is chosen. */
  menu_item_used: {
    /** The item's fixed id: a keybinding action id or a menu command id, never anything typed. */
    item: string;
  };
  /** Whether notifications bring people back, by what they point at. Sent when: A notification is clicked through to what it was about. */
  notification_opened: {
    /** The kind of thing the notification points at, never which one. */
    target:
      | "terminal"
      | "session"
      | "atlas-sign-in"
      | "agent-sign-in"
      | "chat-conversation"
      | "app-update"
      | "settings"
      | "git-panel"
      | "config-file"
      | "pull-request"
      | "timeline-session";
  };
}

export type UiEventName = keyof UiEvents;
