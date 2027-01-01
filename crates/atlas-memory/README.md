# atlas-memory

What Atlas remembers about a project, and the search over it. On-device: the
only text that leaves the machine is what a pass sends to the provider the user
chose, on their own key.

Terms are in `CONTEXT.md` ("Shared memory domain"); decisions in ADR-0010,
0017, 0018, 0019 and 0031. Files on disk and what older versions left behind:
[`MIGRATION.md`](./MIGRATION.md).

## Two stores

| | The record (`record.rs`) | The document index (`corpus.rs`) |
|---|---|---|
| Holds | the shared memory agents read and write: decisions, facts, failures, architecture notes, preferences, the plan, files changed | copies of other tools' text: Claude's memory files, `CLAUDE.md`, `AGENTS.md`, Codex threads, notes, recorded sessions, and the record's own entries. Not source code |
| Is | canonical: every write is a revision in a hash chain | derived: delete it and it is built again |
| Lives | once per repository, at its main worktree | once per launch folder |
| File | `memory.sqlite` | `corpus.sqlite` and one vector file per model |

An agent reaches both through one tool server (`src-tauri/src/commands/memory_server/`,
ADR-0010). Nothing is pushed into a prompt.

```
agent ── memory_search ──▶ record (words + meaning)  ─┐
                      └──▶ memory_retrieve::retrieve ─┴─▶ entries, documents
                                └─▶ MemoryEngine::retrieve (this crate)
```

This crate has no Tauri dependency and knows no agent. The app layer owns
orchestration: `memory_indexer.rs` (open projects, the job queue, the file
watcher), `memory_extract.rs` and `memory_dream.rs` (the model calls).

## What runs in the background

A project's memory opens when a session starts in it, on the first search, or
from the Memory panel. Jobs run in two lanes, so a model call never holds up
indexing.

| When | Job |
|---|---|
| Memory opens | index, promotion, health |
| A turn finishes; an `*.md` file changes; a memory is stored, edited or approved | index (at most one waiting per project) |
| A turn finishes, past the gates; a session ends; a session whose end was missed | extraction |
| Every 30 minutes; after a model change | health |
| Health, at most every 20 h, with `memoryDreams` on | the nightly review, which only proposes |

**Index**: gather the documents (redacted, `agent_memory.rs`), compare content
hashes, embed what is new. A document is embedded as passages of about 1,200
characters, at most twelve, and found by its best one. Without the embedding
model its words are indexed alone, and the first pass with a model embeds it.
The index is locked to plan and to write, never while the model runs.

**Extraction** (`extract.rs`): at least 20 messages, and 3 tool calls since the
last pass; at a session's end, whatever is new. It reads on from where it
stopped in 6,000-character passes. It runs only in a project with a provider
chosen. A provider that fails is left alone for a minute, doubling to an hour,
and the Memory panel says why.

**Health** (`health.rs`): rebuild anything derived that disagrees with the
revisions, snapshot the record daily, archive what expired, link
contradictions, prune old bookkeeping. It never changes a memory's words and
never deletes a revision.

**Promotion** (`global.rs`): a Fact at confidence 0.8 or more, held by two
repositories and in no open contradiction, joins `~/.atlas/memory/`. It is
withdrawn when a repository no longer holds it.

## How document search ranks

`MemoryEngine::retrieve` (`retrieve.rs`):

1. Two legs: cosine over passages (at least 0.30) and BM25 over words.
2. Each leg keeps what it has evidence for. Words: a passage carries a third of
   the query's weight, or half when meaning found nothing there. Meaning: the
   match stands four deviations above the corpus, or is one of the best three
   above a cosine measured for that model.
3. Reciprocal-rank fusion, near-duplicates dropped.
4. With fewer than three hits, promoted facts join at a weight that cannot
   outrank a local one.

A query with no evidence returns nothing. Record search is separate
(`RecordStore::search`, ADR-0031).

**Changing any of this: measure it.** `tests/document_search.rs` asks a real
model 30 questions of this repository's `docs/`, and `tests/search_quality.rs`
does the same for the record. Neither runs in CI, which has no model.

```bash
ATLAS_MINILM_DIR=<model dir> ATLAS_QUALITY_CORPUS=$PWD/docs \
  cargo test -p atlas-memory --test document_search -- --ignored --nocapture
```

## Embedding models

`all-MiniLM-L6-v2` by default, downloaded only when the user asks. Another model
needs its pooling and prompts in `models.rs::embed_spec`; run without them it
answers with worse vectors and no error. Vectors are tagged by model and spec,
and never compared across tags. A new model also needs its own entry in
`retrieve.rs::relevant_cosine`, once measured.

## Modules

| `src/` | |
|---|---|
| `lib.rs` | `MemoryEngine`: open, index, retrieve, evict, heal |
| `corpus.rs`, `docstore.rs` | the document index, its passages and display text |
| `retrieve.rs` | document search and the relevance floor |
| `provider.rs`, `embedding.rs` | the on-device model |
| `record.rs`, `record/legacy.rs` | the record; the one-time import of older logs |
| `store.rs` | the record's in-memory vector index |
| `health.rs` | checks, repairs, snapshot, expiry, pruning |
| `citation.rs` | cited code and whether it still says so |
| `consolidate.rs` | merge proposals and contradiction links |
| `extract.rs`, `dream.rs`, `handoff.rs` | extraction, the nightly review, the handoff note: prompts, gates and parsers, no model call |
| `global.rs`, `amr.rs` | promotion across repositories; the Agent Memory Repo format |

## When something looks wrong

| Symptom | Look at |
|---|---|
| Nothing is extracted | the project has no provider chosen, Shared is off, or the provider is failing (the Memory panel's settings say which) |
| `memory_search` returns no documents | the index has not caught up, or nothing there answers. The log says `indexed <folder>` after each pass |
| Documents are found by exact words only | the embedding model is not downloaded, or its vectors are still being made |
| A memory shows as in conflict | Memory ▸ Review lists every open pair |
