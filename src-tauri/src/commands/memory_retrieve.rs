//! Shared memory — retrieval over the project's **memory index** (the same
//! MiniLM vector store the Memory ▸ Graph / Chat features build).
//!
//! `memory_search` on the memory tool server answers from it alongside the
//! record, so every agent that takes the server reaches the long-term index
//! through one tool (ADR-0010: nothing is pushed per turn any more).
//!
//! Retrieval runs through the fused `MemoryEngine` (HNSW + BM25) using the
//! single app-wide MiniLM provider held by [`MemoryRegistry`] — the same
//! instance the indexer, graph and query share, so the model is never
//! re-loaded here. Without the model, keywords alone answer. **Best-effort**:
//! an unbuilt index or any error is an empty result, and the whole call is
//! time-bounded so it can never stall a tool call.

use std::sync::Arc;
use std::time::Duration;

use tauri::{AppHandle, Manager};

use super::memory_indexer::MemoryRegistry;

/// Hard cap on the whole retrieve (embed + search + corpus read).
const RETRIEVE_TIMEOUT_SECS: u64 = 6;

#[derive(Debug, Clone)]
pub struct RetrievedDoc {
    /// The corpus id of the hit (`shared:<kind>:<entry id>` for a promoted
    /// record entry). Carried so `memory_search` can tell a document that came
    /// from a record entry apart from one that did not.
    pub id: String,
    pub title: String,
    pub source: String,
    pub text: String,
}

/// Retrieve up to `top_k` index docs relevant to `query`, via the fused
/// `MemoryEngine`: HNSW (embedding) + BM25 (keywords),
/// RRF-fused and Jaccard-deduped behind the engine. The memory tool server's
/// `memory_search` is its consumer, so it improves every agent.
///
/// Empty on any failure (no engine, timeout) — callers treat empty as
/// "skip". Time-bounded so it can never stall a tool call.
pub async fn retrieve(
    app: &AppHandle,
    project_path: &str,
    query: &str,
    top_k: usize,
) -> Vec<RetrievedDoc> {
    match tokio::time::timeout(
        Duration::from_secs(RETRIEVE_TIMEOUT_SECS),
        retrieve_engine(app, project_path, query, top_k),
    )
    .await
    {
        Ok(docs) => docs,
        Err(_) => {
            tracing::warn!(target: "atlas::shared_memory", "index retrieval exceeded {RETRIEVE_TIMEOUT_SECS}s; skipping");
            Vec::new()
        }
    }
}

/// Engine-backed retrieval: resolve the project's `MemoryEngine` through the
/// registry, embed+fuse via [`MemoryEngine::retrieve`]
/// using the registry's **shared** provider, and map `atlas_memory::RetrievedDoc`
/// onto the local [`RetrievedDoc`].
async fn retrieve_engine(
    app: &AppHandle,
    project_path: &str,
    query: &str,
    top_k: usize,
) -> Vec<RetrievedDoc> {
    if query.trim().len() < 4 || top_k == 0 {
        return Vec::new();
    }
    let registry = app.state::<Arc<MemoryRegistry>>();
    // Shared on-device provider (loaded once, reused by the indexer). Absent
    // until the model is downloaded: the words of the documents still answer.
    let provider = registry.provider(app).await;
    let Ok(engine) = registry.inner().engine_for_async(project_path).await else {
        return Vec::new();
    };
    engine
        .retrieve(query, top_k, provider.as_deref())
        .await
        .into_iter()
        .map(|d| RetrievedDoc {
            id: d.id,
            title: d.title,
            source: d.source,
            text: d.text,
        })
        .collect()
}

/// Drop one document from the project's index, now rather than at the next
/// whole-corpus pass.
///
/// `memory_forget` calls this so that `{"forgotten": true}` is true of the
/// index as well as the record. An index pass running meanwhile does not bring
/// the document back (`CorpusIndex::apply`). A failure asks for a reindex: a
/// pass that gathers the corpus again no longer finds the entry.
///
/// Returns whether the document was actually removed.
pub async fn evict_doc(app: &AppHandle, project_path: &str, doc_id: &str) -> bool {
    let registry = app.state::<Arc<MemoryRegistry>>();
    let Ok(engine) = registry.inner().engine_for_async(project_path).await else {
        return false;
    };
    // Another folder of the same repository (a worktree) indexes the same
    // record: its copy goes too.
    let mut engines = registry.engines_of_scope(project_path).await;
    if !engines.iter().any(|e| Arc::ptr_eq(e, &engine)) {
        engines.push(engine);
    }
    let id = doc_id.to_string();
    let evicted = tokio::task::spawn_blocking(move || -> anyhow::Result<bool> {
        let mut any = false;
        for engine in engines {
            any |= engine.evict(&id)?;
        }
        Ok(any)
    })
    .await
    .map_err(anyhow::Error::from)
    .and_then(|r| r);
    // A forgotten fact no longer counts towards global memory.
    let _ = registry.enqueue(super::memory_indexer::Job::Compact {
        cwd: project_path.to_string(),
    });
    match evicted {
        Ok(removed) => removed,
        Err(e) => {
            tracing::warn!(target: "atlas::shared_memory", doc_id, "evict failed: {e:#}");
            registry.enqueue_index(project_path);
            false
        }
    }
}

/// [`evict_doc`] for a record entry whose kind is not known any more.
pub async fn evict_entry(app: &AppHandle, project_path: &str, id: i64) {
    for kind in atlas_memory::record::EntryKind::ALL {
        let doc = super::agent_memory::shared_doc_id(kind.as_str(), id);
        evict_doc(app, project_path, &doc).await;
    }
}

/// Drop every document that came from the record, after it was cleared.
pub async fn evict_record(app: &AppHandle, project_path: &str) {
    let registry = app.state::<Arc<MemoryRegistry>>();
    let engines = registry.engines_of_scope(project_path).await;
    let evicted = tokio::task::spawn_blocking(move || {
        engines
            .iter()
            .try_for_each(|e| e.evict_prefix("shared:").map(|_| ()))
    })
    .await
    .map_err(anyhow::Error::from)
    .and_then(|r| r);
    if let Err(e) = evicted {
        tracing::warn!(target: "atlas::shared_memory", "cleared memory not evicted: {e:#}");
        registry.enqueue_index(project_path);
    }
    let _ = registry.enqueue(super::memory_indexer::Job::Compact {
        cwd: project_path.to_string(),
    });
}
