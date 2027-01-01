//! Who uses shared memory: for each session an agent worked in since Atlas
//! started, whether it read memory and how much it saved. The Memory panel
//! shows it per agent, because an agent that never calls the tools looks
//! exactly like one that does until its next mistake. Kept in memory only: it
//! says how the agents installed now behave, not what happened last month.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use parking_lot::Mutex;
use serde::Serialize;

#[derive(Debug, Clone, Default)]
struct SessionUse {
    cwd: String,
    read: bool,
    saved: u32,
}

/// One agent's use of a project's memory since Atlas started.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentUse {
    pub agent: String,
    /// Sessions it was sent a message in while sharing was on.
    pub sessions: u32,
    /// How many of them read memory at least once.
    pub read: u32,
    /// Memories it saved itself, over all of them. What Atlas captures from
    /// its plans and edits is not the agent's doing and is not counted.
    pub saved: u32,
}

/// Keyed by agent and session id, since two agents can share an id (#86).
#[derive(Default)]
pub struct MemoryUse {
    sessions: Mutex<HashMap<(String, String), SessionUse>>,
}

impl MemoryUse {
    fn note(&self, agent: &str, session_id: &str, cwd: &str, what: impl FnOnce(&mut SessionUse)) {
        let mut sessions = self.sessions.lock();
        let key = (agent.to_string(), session_id.to_string());
        let session = sessions.entry(key).or_default();
        if session.cwd.is_empty() {
            session.cwd = cwd.to_string();
        }
        what(session);
    }

    /// The agent was sent a message in this session.
    pub fn worked(&self, agent: &str, session_id: &str, cwd: &str) {
        self.note(agent, session_id, cwd, |_| {});
    }

    /// It read memory, by whichever tool. Writes do not count: recording a
    /// fact is not looking at what was already there.
    pub fn read(&self, agent: &str, session_id: &str, cwd: &str) {
        self.note(agent, session_id, cwd, |s| s.read = true);
    }

    /// It saved a memory.
    pub fn saved(&self, agent: &str, session_id: &str, cwd: &str) {
        self.note(agent, session_id, cwd, |s| s.saved += 1);
    }

    /// Use per agent over the sessions whose directory `in_project` accepts,
    /// by agent id.
    pub fn by_agent(&self, in_project: impl Fn(&str) -> bool) -> Vec<AgentUse> {
        // Copied out: `in_project` may open a store, and a tool call waits on
        // this lock.
        let sessions = self.sessions.lock().clone();
        let mut known: HashMap<String, bool> = HashMap::new();
        let mut agents: BTreeMap<String, AgentUse> = BTreeMap::new();
        for ((agent, _), session) in sessions {
            let ours = *known
                .entry(session.cwd)
                .or_insert_with_key(|cwd| in_project(cwd));
            if !ours {
                continue;
            }
            let row = agents.entry(agent.clone()).or_default();
            row.agent = agent;
            row.sessions += 1;
            row.read += u32::from(session.read);
            row.saved += session.saved;
        }
        agents.into_values().collect()
    }
}

/// How each agent has used `project_path`'s memory since Atlas started.
#[tauri::command(async)]
pub fn memory_agent_use(
    project_path: String,
    usage: tauri::State<'_, Arc<MemoryUse>>,
) -> Vec<AgentUse> {
    usage.by_agent(|cwd| crate::commands::memory_delta::in_project(&project_path, cwd))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn use_is_counted_per_agent_and_project() {
        let usage = MemoryUse::default();
        usage.worked("codex-acp", "s1", "/p");
        usage.worked("codex-acp", "s1", "/p");
        usage.worked("codex-acp", "s2", "/p/wt");
        usage.read("codex-acp", "s2", "/p/wt");
        usage.saved("codex-acp", "s2", "/p/wt");
        usage.saved("codex-acp", "s2", "/p/wt");
        // The same id from another agent is another session.
        usage.worked("opencode", "s1", "/p");
        usage.read("claude-acp", "s9", "/elsewhere");
        let row = |agent: &str, sessions, read, saved| AgentUse {
            agent: agent.into(),
            sessions,
            read,
            saved,
        };
        assert_eq!(
            usage.by_agent(|cwd| cwd.starts_with("/p")),
            [row("codex-acp", 2, 1, 2), row("opencode", 1, 0, 0)]
        );
    }
}
