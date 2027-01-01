# `atlas-memory`: files on disk

Every file this crate writes, and what older versions left behind. What the
crate does is in [`README.md`](./README.md).

## 1. On-disk layout

### Per-project — `<project>/.atlas/memory/`

| Path | Written by | Purpose |
|---|---|---|
| `corpus.sqlite` | `corpus::CorpusIndex` | The document index: docs, BM25 rows, passages and the embedding cache. Replaces `hnsw.usearch` + `manifest.json` + `docstore.json`, which are deleted on first open (derived; the corpus is embedded again once). |
| `corpus.<model>.usearch` | `atlas_retrieval::VectorFile` | One model's vectors, rebuilt from the cache when missing, torn or out of step. Switching back to an earlier model re-embeds nothing. |
| `memory.snapshot.sqlite` | `RecordStore::snapshot_if_due` | The record's daily snapshot (M2). |
| `memory.sqlite.corrupt-<ms>` | `RecordStore::open` | A damaged record set aside; the snapshot is restored in its place. Clearing or purging memory deletes these and the snapshot. |
| `extract-state/<session>.json` | `extract::ExtractState` | How far extraction has read each session. Dropped after 180 days. |
| `extracted/*.md` | older versions | Legacy per-session extraction output, no longer written: folded into the record store once (see `.record-store-migrated` below). |
| `memory.sqlite` (+ `-wal`, `-shm`) | `record::RecordStore` | The shared-memory **record store** (#80): `events`, `entries`, `sessions`, WAL; since schema v5 (M1) `revisions` (canonical, hash-chained), `entries_fts`, `embed_cache`; since v6 (M4) `links`, `episodes`, `feedback`, `dreams`, `dream_proposals`; since v7 the indexes `entries_kind_updated` and `links_b`, which serve the briefing's per-kind listing and citation link lookups (both were table scans). Each migration is one transaction: v5 gives every live entry a `baseline` revision and moves stored vectors into the cache. Lives only at the **scope root** (the repository's main worktree, else the launch directory). Replaces `.atlas/shared-memory/events.jsonl` + `state.json` as the Shared tab's store. |
| `.record-store-migrated` | `record::legacy` | Marker: this directory's legacy `shared-memory/events.jsonl` and `extracted/*.md` were folded into its scope's record store. Written in every worktree that had legacy files; the same fact is kept in the store's `legacy_imports` table. The legacy files are kept one release. |

No longer written or read (#89), safe to delete: `graph/` (the grafeo graph;
its content — the legacy shared log — lives in the record store),
`.shared-memory-imported` (its marker), and `.consolidation_lock` /
`.consolidation_state.json` (the dream gates' lock and state; the memdir they
pruned is no longer written, and the record store caps what it shows per kind).

### Global (cross-project) — `~/.atlas/memory/`

| Path | Purpose |
|---|---|
| `MEMORY.md` | Human-readable promoted list, newest first, kept **< 200 lines** (oldest bullets trimmed). |
| `global-promoted.jsonl` | Every promoted memory (`{"content": …}` per line, promotion order, never trimmed) — what global recall searches, together with `MEMORY.md` for promotions older than this file. |
| `confirmed-settings.json` | The `.atlas/` memory settings this user chose in Atlas, by path and content hash: a settings file that is part of a repository is ignored until it is listed here. |
| `global-candidates.json` | Promotion ledger — tracks which content hashes have been seen, in which repositories, and whether they've been promoted. |

Promotion (#89) runs over each repository's record store: a Fact at confidence
≥ 0.8 whose content hash is recorded from ≥ 2 repositories is promoted once.
`global-graph/`, written by older versions, is no longer read. Every promotion
it held was also written to `MEMORY.md`, so recall still finds those older
promotions — except any the list's 200-line cap had already trimmed. Ledger
rows written before #89 (`preference` / `constraint`, keyed by an older hash)
are kept as they are.

The global dir resolves to `~/.atlas/memory/` by default, or the
`ATLAS_GLOBAL_MEMORY_DIR` override (see §3).

### Agent Memory Repo mirror — `~/.atlas/memory-repos/<repo>-<8 hex>/` (M4)

Written only with the setting `memoryRepoMirror` on: a local git repository
(`MEMORY.md`, `decisions.md`, `architecture.md`, `facts.md`, `failures.md`)
holding active, non-stale memories. Derived: deleting it loses nothing, and a
purge rewrites it with fresh history. No remote, nothing is pushed.

---

## 2. Left behind by older versions

- `<project>/.atlas/memory-index/index.json` (and `.bak`): the flat vector
  index before this crate. Neither read nor written; left where it is.
- `<project>/.atlas/shared-memory/events.jsonl`: folded into the record once by
  `record::legacy` (`.record-store-migrated` marks it done).
- In `corpus.sqlite`, documents indexed before passages existed have none; the
  next pass with a model embeds them again.

## 3. Environment

| Variable | Effect |
|---|---|
| `ATLAS_GLOBAL_MEMORY_DIR` | Replaces `~/.atlas/memory/`. Tests set it so they never touch the real one. |
| `ATLAS_MINILM_DIR` | A model directory, for the tests marked `#[ignore]` that need one. The app does not read it. |
