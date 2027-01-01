//! The corpus index: the project's foreign memory documents (agent memory
//! files, instructions, notes, captured sessions) for retrieval. SQLite is
//! the source of truth for the documents and their cached vectors; the
//! per-model usearch file is a projection rebuilt from the cache whenever it
//! is missing, torn or out of step — without the model.
//!
//! A model reads a few hundred words at once, so a document is embedded as
//! **passages** ([`passages`]), one vector each, and found by its best one.
//!
//! `corpus.sqlite` (WAL) holds `meta` (model, dims), `docs` (id, content hash,
//! corpus tag, title, source, text, scope), `docs_fts` (BM25, written in the
//! same transaction as its row), `passages` (vector key, document, passage
//! hash) and `embed_cache` (f16 vectors keyed by model + passage hash). Its
//! vector file is `corpus.<model-slug>.usearch` beside it.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::Result;
use atlas_retrieval::codec::{cache_key, from_f16, slug, to_f16, vkey};
use atlas_retrieval::vectors::VectorFile;
use rusqlite::{params, Connection, OptionalExtension};

use crate::docstore::{split_embedded, DocText};
use crate::{CorpusDoc, IndexStats, DIM, PROVIDER_NAME};

pub const DB_FILE: &str = "corpus.sqlite";

/// The files the corpus index lived in before it moved into SQLite. They are
/// derived (rebuilt from the corpus), so the first open deletes them.
const LEGACY_FILES: [&str; 3] = ["hnsw.usearch", "manifest.json", "docstore.json"];

/// What an index pass must do: ids index into the caller's docs.
pub struct Plan {
    /// The model the plan was made for; [`CorpusIndex::apply`] refuses another's.
    pub model: String,
    /// Docs new or changed (written as rows).
    pub upsert: Vec<String>,
    /// Docs gone from the corpus.
    pub delete: Vec<String>,
    /// The passages with no cached vector for the current model:
    /// `(passage hash, text to embed)`.
    pub need_embed: Vec<(String, String)>,
    pub unchanged: usize,
}

pub struct CorpusIndex {
    dir: PathBuf,
    conn: Mutex<Connection>,
    model: String,
    dims: usize,
    vectors: VectorFile,
    /// The database was damaged and replaced by an empty one on open (taken
    /// by the next health pass).
    pub recreated: bool,
    /// Docs evicted since the last [`plan`](Self::plan): the pass applying it
    /// gathered them before they were forgotten, and must not bring them back.
    evicted: BTreeSet<String>,
    _fallback: Option<PrivateDirectory>,
}

struct PrivateDirectory(PathBuf);

impl Drop for PrivateDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// About how much of a document one vector stands for: what the smallest
/// catalog models read at once (256 tokens and up).
const PASSAGE_CHARS: usize = 1200;
/// At most this many passages of one document are embedded (about 14 KB, more
/// than a recorded session's share of the corpus); the words of the rest are
/// still indexed. Embedding is on the CPU for most users, a passage at a
/// time, and one huge file must not cost minutes of it.
const MAX_PASSAGES: usize = 12;

/// `text` (a document as the indexer hands it over: title, blank line, body)
/// cut into the passages embedded for it. Each carries the title, breaks at
/// paragraphs, then lines, then words, and is about [`PASSAGE_CHARS`] long.
pub(crate) fn passages(text: &str) -> Vec<String> {
    let (title, body) = split_embedded(text);
    if text.len() <= PASSAGE_CHARS || body.trim().is_empty() {
        return vec![text.to_string()];
    }
    let room = PASSAGE_CHARS.saturating_sub(title.len() + 2).max(400);
    let mut out: Vec<String> = Vec::new();
    let mut rest = body.trim();
    while !rest.is_empty() && out.len() < MAX_PASSAGES {
        let cut = passage_end(rest, room);
        let (head, tail) = rest.split_at(cut);
        if !head.trim().is_empty() {
            out.push(format!("{title}\n\n{}", head.trim()));
        }
        rest = tail.trim_start();
    }
    out
}

/// Where a passage of at most `room` bytes starting `s` ends: the last
/// paragraph, line or word break in its second half, or `room` itself.
fn passage_end(s: &str, room: usize) -> usize {
    if s.len() <= room {
        return s.len();
    }
    let mut end = room;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    let window = &s[..end];
    ["\n\n", "\n", " "]
        .iter()
        .find_map(|sep| window.rfind(sep).filter(|at| *at >= end / 2))
        .unwrap_or(end)
}

pub(crate) fn passage_hash(passage: &str) -> String {
    blake3::hash(passage.as_bytes()).to_hex().to_string()
}

/// A passage's usearch key: from its document and place, so it keeps its key
/// across edits.
fn passage_key(id: &str, n: usize) -> i64 {
    vkey(blake3::hash(format!("{id}\0{n}").as_bytes()).as_bytes())
}

fn vector_path(dir: &Path, model: &str) -> PathBuf {
    dir.join(format!("corpus.{}.usearch", slug(model)))
}

/// The `meta` row present while `model`'s vector file may be behind the
/// cache: a pass committed vectors its save has not written yet (a failed
/// save, or a crash in between). Heal rebuilds while it is set.
fn dirty_key(model: &str) -> String {
    format!("vectors_dirty:{model}")
}

/// Open `corpus.sqlite` in `dir` with its schema, or fail (a damaged file).
fn open_db(dir: &Path) -> Result<Connection> {
    let conn = Connection::open(dir.join(DB_FILE))?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    // A forgotten document's text is overwritten, not left in a free page.
    conn.pragma_update(None, "secure_delete", "ON")?;
    conn.execute_batch(&format!(
        // `docs.vkey` is the vector key a whole document had before passages;
        // unused, and kept so an older build still opens the file.
        "CREATE TABLE IF NOT EXISTS meta (k TEXT PRIMARY KEY, v TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS docs (
             id TEXT PRIMARY KEY, vkey INTEGER NOT NULL, content_hash TEXT NOT NULL,
             corpus TEXT NOT NULL, title TEXT NOT NULL, source TEXT NOT NULL, text TEXT NOT NULL,
             scope TEXT NOT NULL DEFAULT 'repo');
         CREATE TABLE IF NOT EXISTS passages (vkey INTEGER PRIMARY KEY, doc TEXT NOT NULL,
             hash TEXT NOT NULL);
         CREATE INDEX IF NOT EXISTS passages_doc ON passages(doc);
         CREATE VIRTUAL TABLE IF NOT EXISTS docs_fts USING fts5(title, text, content='',
             contentless_delete=1, tokenize='{}');
         CREATE TABLE IF NOT EXISTS embed_cache (key BLOB PRIMARY KEY, model TEXT NOT NULL,
             dims INTEGER NOT NULL, vec BLOB NOT NULL);",
        crate::record::FTS_TOKENIZE
    ))?;
    let quick: String = conn.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
    if quick != "ok" {
        anyhow::bail!("quick_check: {quick}");
    }
    Ok(conn)
}

impl CorpusIndex {
    /// Never reuse a shared temp corpus, even for two failing opens of the same
    /// project. Exclusive directory creation also rejects pre-planted links.
    pub fn open_fallback() -> Result<Self> {
        static SERIAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        for _ in 0..64 {
            let serial = SERIAL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let dir = std::env::temp_dir().join(format!(
                "atlas-corpus-{}-{nanos}-{serial}",
                std::process::id()
            ));
            let mut builder = std::fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            match builder.create(&dir) {
                Ok(()) => {
                    let owned = PrivateDirectory(dir);
                    let mut corpus = Self::open(&owned.0)?;
                    corpus._fallback = Some(owned);
                    return Ok(corpus);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            }
        }
        anyhow::bail!("could not allocate a private corpus directory")
    }

    /// Open (creating if needed) the corpus index in `dir`, and heal its
    /// vector file from the cache. A damaged database is kept as
    /// `corpus.sqlite.corrupt-<ms>` and replaced by an empty one: the corpus
    /// is derived, so the next index pass gathers it again.
    pub fn open(dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(dir)?;
        for f in LEGACY_FILES {
            let _ = std::fs::remove_file(dir.join(f));
        }
        let mut recreated = false;
        let conn = match open_db(dir) {
            Ok(conn) => conn,
            Err(e) => {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_millis());
                tracing::warn!(
                    target: "atlas_memory",
                    "corpus index at {} is damaged ({e:#}); starting it again",
                    dir.display()
                );
                for suffix in ["", "-wal", "-shm"] {
                    let from = dir.join(format!("{DB_FILE}{suffix}"));
                    if from.exists() {
                        std::fs::rename(
                            &from,
                            dir.join(format!("{DB_FILE}{suffix}.corrupt-{now}")),
                        )?;
                    }
                }
                recreated = true;
                open_db(dir)?
            }
        };
        let meta = |k: &str| -> Option<String> {
            conn.query_row("SELECT v FROM meta WHERE k = ?1", [k], |r| r.get(0))
                .optional()
                .ok()
                .flatten()
        };
        let model = meta("model").unwrap_or_else(|| PROVIDER_NAME.to_string());
        let dims = meta("dims").and_then(|d| d.parse().ok()).unwrap_or(DIM);
        let (vectors, _) = VectorFile::open(vector_path(dir, &model), dims)?;
        let mut me = Self {
            dir: dir.to_path_buf(),
            conn: Mutex::new(conn),
            model,
            dims,
            vectors,
            recreated,
            evicted: BTreeSet::new(),
            _fallback: None,
        };
        me.heal()?;
        Ok(me)
    }

    fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn model(&self) -> &str {
        &self.model
    }

    pub fn dims(&self) -> usize {
        self.dims
    }

    fn vectors_dirty(&self) -> bool {
        self.conn()
            .query_row(
                "SELECT 1 FROM meta WHERE k = ?1",
                [dirty_key(&self.model)],
                |_| Ok(()),
            )
            .optional()
            .ok()
            .flatten()
            .is_some()
    }

    /// The vector file was saved: it holds what the cache holds.
    fn mark_vectors_saved(&self) {
        if let Err(e) = self
            .conn()
            .execute("DELETE FROM meta WHERE k = ?1", [dirty_key(&self.model)])
        {
            tracing::warn!(target: "atlas_memory", "corpus vector flag not cleared: {e}");
        }
    }

    /// Make the vector file hold exactly the passages that have a cached vector
    /// for the current model; rebuild it from the cache when they differ or
    /// an earlier pass did not save it. A failed save is logged and retried
    /// later, never an error. Returns how many vectors a rebuild wrote (0
    /// when it was in step).
    pub fn heal(&mut self) -> Result<usize> {
        let want: Vec<(i64, Vec<f32>)> = {
            let conn = self.conn();
            let mut docs = conn.prepare("SELECT vkey, hash FROM passages")?;
            let mut get = conn.prepare_cached("SELECT vec FROM embed_cache WHERE key = ?1")?;
            let mut out = Vec::new();
            for row in docs.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
                let (k, hash) = row?;
                if let Some(b) = get
                    .query_row([&cache_key(&self.model, &hash)[..]], |r| {
                        r.get::<_, Vec<u8>>(0)
                    })
                    .optional()?
                {
                    out.push((k, from_f16(&b)));
                }
            }
            out
        };
        let in_step = !self.vectors_dirty()
            && self.vectors.len() == want.len()
            && want.iter().all(|(k, _)| self.vectors.contains(*k));
        if in_step {
            // A save an earlier pass could not finish is retried here.
            if self.vectors.has_unsaved() {
                if let Err(e) = self.vectors.save() {
                    tracing::warn!(
                        target: "atlas_memory",
                        "corpus vector save failed (retried later): {e}"
                    );
                }
            }
            return Ok(0);
        }
        let path = vector_path(&self.dir, &self.model);
        let _ = std::fs::remove_file(&path);
        let (fresh, _) = VectorFile::open(path, self.dims)?;
        for (k, v) in &want {
            if v.len() == self.dims {
                fresh.add(*k, v)?;
            }
        }
        // Kept even when the save fails: it stays unsaved, so the next pass
        // retries it, and the dirty flag makes the next open rebuild again.
        self.vectors = fresh;
        match self.vectors.save() {
            Ok(()) => self.mark_vectors_saved(),
            Err(e) => tracing::warn!(
                target: "atlas_memory",
                "corpus vector save failed (retried later): {e}"
            ),
        }
        tracing::info!(target: "atlas_memory", "corpus vectors rebuilt from cache: {}", want.len());
        Ok(want.len())
    }

    /// Drop cached vectors of passages no document has any more, under every
    /// model the cache holds. Returns how many went.
    pub fn collect_garbage(&self) -> Result<usize> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let hashes: Vec<String> = tx
            .prepare("SELECT DISTINCT hash FROM passages")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        // Before the first pass there is nothing to compare with.
        if hashes.is_empty() {
            return Ok(0);
        }
        let models: Vec<String> = tx
            .prepare("SELECT DISTINCT model FROM embed_cache")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let live: std::collections::HashSet<[u8; 32]> = models
            .iter()
            .flat_map(|m| hashes.iter().map(move |h| cache_key(m, h)))
            .collect();
        let dead: Vec<Vec<u8>> = tx
            .prepare("SELECT key FROM embed_cache")?
            .query_map([], |r| r.get::<_, Vec<u8>>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter()
            .filter(|k| <[u8; 32]>::try_from(k.as_slice()).map_or(true, |k| !live.contains(&k)))
            .collect();
        for key in &dead {
            tx.execute("DELETE FROM embed_cache WHERE key = ?1", [key])?;
        }
        tx.commit()?;
        Ok(dead.len())
    }

    /// Rebuild `docs_fts` from `docs` when they disagree. Returns whether it did.
    pub fn repair_fts(&self) -> Result<bool> {
        let conn = self.conn();
        let missing: i64 = conn.query_row(
            "SELECT COUNT(*) FROM docs WHERE rowid NOT IN (SELECT rowid FROM docs_fts)",
            [],
            |r| r.get(0),
        )?;
        let extra: i64 = conn.query_row(
            "SELECT COUNT(*) FROM docs_fts WHERE rowid NOT IN (SELECT rowid FROM docs)",
            [],
            |r| r.get(0),
        )?;
        if missing + extra == 0 {
            return Ok(false);
        }
        conn.execute_batch(
            "INSERT INTO docs_fts(docs_fts) VALUES('delete-all');
             INSERT INTO docs_fts (rowid, title, text) SELECT rowid, title, text FROM docs;",
        )?;
        Ok(true)
    }

    /// What indexing the words of `docs` (the whole corpus) must do when no
    /// model is loaded: only content decides. A doc written this way has no
    /// cached vector, so the first pass with a model ([`plan`](Self::plan))
    /// embeds it.
    pub fn plan_words(&mut self, docs: &[CorpusDoc]) -> Result<Plan> {
        let mut plan = self.plan(docs)?;
        let stored: HashMap<String, String> = self
            .conn()
            .prepare("SELECT id, content_hash FROM docs")?
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let hashes: HashMap<&str, &str> = docs
            .iter()
            .map(|d| (d.id.as_str(), d.content_hash.as_str()))
            .collect();
        let before = plan.upsert.len();
        plan.upsert
            .retain(|id| stored.get(id).map(String::as_str) != hashes.get(id.as_str()).copied());
        plan.unchanged += before - plan.upsert.len();
        plan.need_embed.clear();
        Ok(plan)
    }

    /// What indexing `docs` (the whole corpus) must do.
    pub fn plan(&mut self, docs: &[CorpusDoc]) -> Result<Plan> {
        self.evicted.clear();
        let model = self.model.clone();
        let conn = self.conn();
        let stored: HashMap<String, String> = conn
            .prepare("SELECT id, content_hash FROM docs")?
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let mut get = conn.prepare_cached("SELECT 1 FROM embed_cache WHERE key = ?1")?;
        let mut hashes_of = conn.prepare_cached("SELECT hash FROM passages WHERE doc = ?1")?;
        let mut is_cached = |hash: &str| -> rusqlite::Result<bool> {
            Ok(get
                .query_row([&cache_key(&model, hash)[..]], |_| Ok(()))
                .optional()?
                .is_some())
        };
        let mut plan = Plan {
            model: model.clone(),
            upsert: vec![],
            delete: vec![],
            need_embed: vec![],
            unchanged: 0,
        };
        let mut wanted: BTreeSet<String> = BTreeSet::new();
        let present: BTreeSet<&str> = docs.iter().map(|d| d.id.as_str()).collect();
        for d in docs {
            if stored.get(&d.id).is_some_and(|h| *h == d.content_hash) {
                // Unchanged: its stored passages say what it needs, without
                // cutting it up again. None yet means an index from before
                // passages.
                let hashes: Vec<String> = hashes_of
                    .query_map([&d.id], |r| r.get(0))?
                    .collect::<rusqlite::Result<_>>()?;
                let mut held = !hashes.is_empty();
                for hash in &hashes {
                    held = held && is_cached(hash)?;
                }
                if held {
                    plan.unchanged += 1;
                    continue;
                }
            }
            plan.upsert.push(d.id.clone());
            for passage in passages(&d.text) {
                let hash = passage_hash(&passage);
                if !is_cached(&hash)? && wanted.insert(hash.clone()) {
                    plan.need_embed.push((hash, passage));
                }
            }
        }
        let mut gone: Vec<String> = stored
            .keys()
            .filter(|id| !present.contains(id.as_str()))
            .cloned()
            .collect();
        gone.sort();
        plan.delete = gone;
        Ok(plan)
    }

    /// Keep freshly embedded passages at once, before the pass that needs
    /// them is written: a pass cut short (the app quit) resumes from here.
    pub fn cache_vectors(&self, vectors: &[(String, Vec<f32>)], model: &str) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        for (hash, v) in vectors {
            tx.execute(
                "INSERT OR REPLACE INTO embed_cache (key, model, dims, vec) VALUES (?1, ?2, ?3, ?4)",
                params![&cache_key(model, hash)[..], model, v.len() as i64, to_f16(v)],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Write a plan: docs, FTS rows and fresh vectors in one transaction,
    /// then the vector file (saved only when it changed). `fresh` holds the
    /// new vectors by passage hash. A failed save
    /// leaves the file behind the database, flagged dirty until a save
    /// succeeds; the next pass or open retries it.
    pub fn apply(
        &mut self,
        plan: &Plan,
        docs: &[CorpusDoc],
        fresh: &HashMap<String, Vec<f32>>,
    ) -> Result<IndexStats> {
        if plan.model != self.model {
            anyhow::bail!(
                "planned for model {}, index is on {} now",
                plan.model,
                self.model
            );
        }
        let by_id: HashMap<&str, &CorpusDoc> = docs.iter().map(|d| (d.id.as_str(), d)).collect();
        let mut added_vectors: Vec<(i64, Vec<f32>)> = Vec::new();
        let mut gone_vectors: Vec<i64> = Vec::new();
        let mut added = 0;
        let mut updated = 0;
        {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            for id in &plan.upsert {
                let Some(d) = by_id.get(id.as_str()) else {
                    continue;
                };
                if self.evicted.contains(id) {
                    continue;
                }
                let existed = tx
                    .query_row("SELECT rowid FROM docs WHERE id = ?1", [id], |r| {
                        r.get::<_, i64>(0)
                    })
                    .optional()?;
                if let Some(rowid) = existed {
                    tx.execute("DELETE FROM docs_fts WHERE rowid = ?1", [rowid])?;
                    updated += 1;
                } else {
                    added += 1;
                }
                let (title, body) = split_embedded(&d.text);
                let scope = if id.ends_with("@global") {
                    "user"
                } else {
                    "repo"
                };
                tx.execute(
                    "INSERT INTO docs (id, vkey, content_hash, corpus, title, source, text, scope) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?4, ?6, ?7) \
                     ON CONFLICT(id) DO UPDATE SET content_hash = excluded.content_hash, \
                     corpus = excluded.corpus, title = excluded.title, source = excluded.source, \
                     text = excluded.text, scope = excluded.scope",
                    params![id, passage_key(id, 0), d.content_hash, d.corpus, title, body, scope],
                )?;
                let rowid: i64 =
                    tx.query_row("SELECT rowid FROM docs WHERE id = ?1", [id], |r| r.get(0))?;
                tx.execute(
                    "INSERT INTO docs_fts (rowid, title, text) SELECT rowid, title, text FROM docs \
                     WHERE rowid = ?1",
                    [rowid],
                )?;
                gone_vectors.extend(take_passages(&tx, id)?);
                for (n, passage) in passages(&d.text).into_iter().enumerate() {
                    let (key, hash) = (passage_key(id, n), passage_hash(&passage));
                    let cached = &cache_key(&self.model, &hash)[..];
                    tx.execute(
                        "INSERT OR REPLACE INTO passages (vkey, doc, hash) VALUES (?1, ?2, ?3)",
                        params![key, id, hash],
                    )?;
                    if let Some(v) = fresh.get(&hash) {
                        tx.execute(
                            "INSERT OR REPLACE INTO embed_cache (key, model, dims, vec) VALUES (?1, ?2, ?3, ?4)",
                            params![cached, self.model, v.len() as i64, to_f16(v)],
                        )?;
                        added_vectors.push((key, v.clone()));
                    } else if let Some(b) = tx
                        .query_row(
                            "SELECT vec FROM embed_cache WHERE key = ?1",
                            [cached],
                            |r| r.get::<_, Vec<u8>>(0),
                        )
                        .optional()?
                    {
                        added_vectors.push((key, from_f16(&b)));
                    }
                }
            }
            for id in &plan.delete {
                if let Some(rowid) = tx
                    .query_row("SELECT rowid FROM docs WHERE id = ?1", [id], |r| {
                        r.get::<_, i64>(0)
                    })
                    .optional()?
                {
                    tx.execute("DELETE FROM docs_fts WHERE rowid = ?1", [rowid])?;
                }
                gone_vectors.extend(take_passages(&tx, id)?);
                tx.execute("DELETE FROM docs WHERE id = ?1", [id])?;
            }
            tx.execute(
                "INSERT OR REPLACE INTO meta (k, v) VALUES ('model', ?1), ('dims', ?2)",
                params![self.model, self.dims.to_string()],
            )?;
            if !added_vectors.is_empty() || !gone_vectors.is_empty() {
                tx.execute(
                    "INSERT OR REPLACE INTO meta (k, v) VALUES (?1, '1')",
                    [dirty_key(&self.model)],
                )?;
            }
            tx.commit()?;
        }
        for key in &gone_vectors {
            self.vectors.remove(*key);
        }
        for (k, v) in &added_vectors {
            if v.len() == self.dims {
                self.vectors.add(*k, v)?;
            }
        }
        if self.vectors.has_unsaved() {
            if let Err(e) = self.vectors.save() {
                tracing::warn!(
                    target: "atlas_memory",
                    "corpus vector save failed (retried by the next pass): {e}"
                );
            }
        }
        if !self.vectors.has_unsaved() {
            self.mark_vectors_saved();
        }
        Ok(IndexStats {
            added,
            updated,
            deleted: plan.delete.len(),
            unchanged: plan.unchanged,
        })
    }

    /// `(doc id, cosine)` nearest `q`, best first, each document by its best
    /// passage. `k` counts passages looked at, so fewer documents come back.
    pub fn search_dense(&self, q: &[f32], k: usize) -> Vec<(String, f32)> {
        let hits = self.vectors.search(q, k);
        let conn = self.conn();
        // One statement for all of them: a query ranks the whole corpus.
        let Ok(mut doc_of) = conn.prepare_cached("SELECT doc FROM passages WHERE vkey = ?1") else {
            return Vec::new();
        };
        let mut seen: BTreeSet<String> = BTreeSet::new();
        hits.into_iter()
            .filter_map(|(key, sim)| {
                let doc: String = doc_of.query_row([key], |r| r.get(0)).optional().ok()??;
                seen.insert(doc.clone()).then_some((doc, sim))
            })
            .collect()
    }

    /// How many passages have a vector.
    pub fn passages_len(&self) -> usize {
        self.vectors.len()
    }

    /// How many docs contain a word of `q`.
    pub fn count_bm25(&self, q: &str) -> Result<usize> {
        let Some(m) = crate::record::fts_query(q) else {
            return Ok(0);
        };
        let n: i64 = self
            .conn()
            .prepare_cached("SELECT COUNT(*) FROM docs_fts WHERE docs_fts MATCH ?1")?
            .query_row([m], |r| r.get(0))?;
        Ok(usize::try_from(n).unwrap_or(0))
    }

    /// Doc ids whose words match `q` (BM25), best first.
    pub fn search_bm25(&self, q: &str, k: usize) -> Result<Vec<String>> {
        let Some(m) = crate::record::fts_query(q) else {
            return Ok(Vec::new());
        };
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT d.id FROM docs_fts f JOIN docs d ON d.rowid = f.rowid \
             WHERE docs_fts MATCH ?1 ORDER BY f.rank LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![m, k as i64], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn doc(&self, id: &str) -> Option<DocText> {
        self.conn()
            .query_row(
                "SELECT title, source, text FROM docs WHERE id = ?1",
                [id],
                |r| {
                    Ok(DocText {
                        title: r.get(0)?,
                        source: r.get(1)?,
                        text: r.get(2)?,
                    })
                },
            )
            .optional()
            .ok()
            .flatten()
    }

    pub fn corpus_of(&self, id: &str) -> Option<String> {
        self.conn()
            .query_row("SELECT corpus FROM docs WHERE id = ?1", [id], |r| r.get(0))
            .optional()
            .ok()
            .flatten()
    }

    /// One vector for the whole of doc `id` (the mean of its passages') while
    /// its stored content still hashes to `hash` and every passage has one.
    pub fn vector(&self, id: &str, hash: &str) -> Option<Vec<f32>> {
        let conn = self.conn();
        conn.query_row(
            "SELECT 1 FROM docs WHERE id = ?1 AND content_hash = ?2",
            [id, hash],
            |_| Ok(()),
        )
        .optional()
        .ok()
        .flatten()?;
        let hashes: Vec<String> = conn
            .prepare_cached("SELECT hash FROM passages WHERE doc = ?1")
            .ok()?
            .query_map([id], |r| r.get(0))
            .ok()?
            .collect::<rusqlite::Result<_>>()
            .ok()?;
        let mut mean = vec![0f32; self.dims];
        for hash in &hashes {
            let bytes: Vec<u8> = conn
                .query_row(
                    "SELECT vec FROM embed_cache WHERE key = ?1",
                    [&cache_key(&self.model, hash)[..]],
                    |r| r.get(0),
                )
                .optional()
                .ok()
                .flatten()?;
            for (sum, x) in mean.iter_mut().zip(from_f16(&bytes)) {
                *sum += x;
            }
        }
        let norm = mean.iter().map(|x| x * x).sum::<f32>().sqrt();
        if norm <= f32::EPSILON {
            return None;
        }
        mean.iter_mut().for_each(|x| *x /= norm);
        Some(mean)
    }

    /// Remove doc `id`. Returns whether it was indexed.
    pub fn evict(&mut self, id: &str) -> Result<bool> {
        let existed = self
            .conn()
            .query_row("SELECT 1 FROM docs WHERE id = ?1", [id], |_| Ok(()))
            .optional()?
            .is_some();
        if existed {
            let plan = Plan {
                model: self.model.clone(),
                upsert: vec![],
                delete: vec![id.to_string()],
                need_embed: vec![],
                unchanged: 0,
            };
            self.apply(&plan, &[], &HashMap::new())?;
        }
        self.evicted.insert(id.to_string());
        Ok(existed)
    }

    /// Remove every doc whose id starts with `prefix`. Returns how many went.
    pub fn evict_prefix(&mut self, prefix: &str) -> Result<usize> {
        let ids: Vec<String> = self
            .conn()
            .prepare("SELECT id FROM docs WHERE substr(id, 1, ?2) = ?1")?
            .query_map(params![prefix, prefix.chars().count() as i64], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        for id in &ids {
            self.evict(id)?;
        }
        Ok(ids.len())
    }

    /// Point the index at another model: its own vector file, the same docs
    /// and cache. Docs whose vectors that model already cached are back at
    /// once; the rest are embedded by the next pass.
    pub fn switch_model(&mut self, model: &str, dims: usize) -> Result<()> {
        self.model = model.to_string();
        self.dims = dims;
        let (v, _) = VectorFile::open(vector_path(&self.dir, model), dims)?;
        self.vectors = v;
        self.conn().execute(
            "INSERT OR REPLACE INTO meta (k, v) VALUES ('model', ?1), ('dims', ?2)",
            params![model, dims.to_string()],
        )?;
        self.heal()?;
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.conn()
            .query_row("SELECT COUNT(*) FROM docs", [], |r| r.get::<_, i64>(0))
            .unwrap_or(0) as usize
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Drop doc `id`'s passage rows, returning their vector keys.
fn take_passages(tx: &rusqlite::Transaction<'_>, id: &str) -> Result<Vec<i64>> {
    let keys: Vec<i64> = tx
        .prepare_cached("SELECT vkey FROM passages WHERE doc = ?1")?
        .query_map([id], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    tx.execute("DELETE FROM passages WHERE doc = ?1", [id])?;
    Ok(keys)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(i: usize) -> Vec<f32> {
        let mut v = vec![0.0; DIM];
        v[i] = 1.0;
        v
    }

    fn index(idx: &mut CorpusIndex, hash: &str, v: Vec<f32>) {
        let docs = vec![CorpusDoc {
            id: "note:a".into(),
            text: "a note".into(),
            content_hash: hash.into(),
            corpus: "note".into(),
        }];
        let plan = idx.plan(&docs).unwrap();
        let fresh = HashMap::from([(passage_hash("a note"), v)]);
        idx.apply(&plan, &docs, &fresh).unwrap();
    }

    #[test]
    fn fallback_indexes_never_share_documents_and_are_removed_on_drop() {
        let mut first = CorpusIndex::open_fallback().unwrap();
        let second = CorpusIndex::open_fallback().unwrap();
        assert_ne!(first.dir, second.dir);
        index(&mut first, "only-first", unit(0));
        assert!(first.doc("note:a").is_some());
        assert!(second.doc("note:a").is_none());
        let dir = first.dir.clone();
        drop(first);
        assert!(!dir.exists(), "private fallback must be cleaned up");
    }

    /// A pass embeds without the lock, so a forget can land between its plan
    /// and its write: the forgotten text must not come back with the write.
    #[test]
    fn a_doc_evicted_while_a_pass_embeds_stays_gone() {
        let dir = tempfile::tempdir().unwrap();
        let mut idx = CorpusIndex::open(dir.path()).unwrap();
        index(&mut idx, "h1", unit(0));
        let docs = vec![CorpusDoc {
            id: "note:a".into(),
            text: "a changed note".into(),
            content_hash: "h2".into(),
            corpus: "note".into(),
        }];
        let plan = idx.plan(&docs).unwrap();
        assert!(idx.evict("note:a").unwrap());
        let fresh = HashMap::from([(passage_hash("a changed note"), unit(1))]);
        idx.apply(&plan, &docs, &fresh).unwrap();
        assert!(idx.doc("note:a").is_none());
        assert!(idx.search_dense(&unit(1), 1).is_empty());

        // The next pass gathers the corpus again; a doc in it is really there.
        let plan = idx.plan(&docs).unwrap();
        idx.apply(&plan, &docs, &fresh).unwrap();
        assert!(idx.doc("note:a").is_some());
    }

    #[test]
    fn a_plan_for_another_model_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let mut idx = CorpusIndex::open(dir.path()).unwrap();
        let plan = idx.plan(&[]).unwrap();
        idx.switch_model("other", DIM).unwrap();
        assert!(idx.apply(&plan, &[], &HashMap::new()).is_err());
    }

    /// A document is found by any of its passages, not only by how it starts,
    /// and an edit embeds only the passage it changed.
    #[test]
    fn a_long_document_is_indexed_by_passage() {
        let dir = tempfile::tempdir().unwrap();
        let mut idx = CorpusIndex::open(dir.path()).unwrap();
        let para = |n: usize| format!("Paragraph {n}. {}", "word ".repeat(180));
        let doc = |body: String| {
            let text = format!("Guide\n\n{body}");
            vec![CorpusDoc {
                id: "note:long".into(),
                content_hash: passage_hash(&text),
                text,
                corpus: "note".into(),
            }]
        };
        let docs = doc([para(1), para(2), para(3)].join("\n\n"));
        let cut = passages(&docs[0].text);
        assert_eq!(cut.len(), 3);
        assert!(cut.iter().all(|p| p.starts_with("Guide\n\n")));

        let plan = idx.plan(&docs).unwrap();
        let fresh: HashMap<String, Vec<f32>> = plan
            .need_embed
            .iter()
            .enumerate()
            .map(|(n, (hash, _))| (hash.clone(), unit(n)))
            .collect();
        idx.apply(&plan, &docs, &fresh).unwrap();
        assert_eq!(idx.passages_len(), 3);
        let hits = idx.search_dense(&unit(2), 3);
        assert_eq!(hits.len(), 1, "one document, however many passages match");
        assert!(hits[0].1 > 0.99, "found by its last passage");
        assert_eq!(idx.plan(&docs).unwrap().unchanged, 1);

        let edited = doc([para(1), para(2), para(9)].join("\n\n"));
        let plan = idx.plan(&edited).unwrap();
        assert_eq!(plan.need_embed.len(), 1);
        idx.apply(&plan, &edited, &HashMap::new()).unwrap();
        assert_eq!(idx.passages_len(), 2, "the old passage's vector is gone");

        idx.evict("note:long").unwrap();
        assert_eq!(idx.passages_len(), 0);
    }

    /// Every edit left the old text's vector behind for good.
    #[test]
    fn vectors_of_passages_no_document_has_are_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let mut idx = CorpusIndex::open(dir.path()).unwrap();
        index(&mut idx, "h1", unit(0));
        idx.cache_vectors(&[(passage_hash("gone"), unit(1))], "another-model")
            .unwrap();
        idx.cache_vectors(&[(passage_hash("a note"), unit(1))], "another-model")
            .unwrap();
        assert_eq!(idx.collect_garbage().unwrap(), 1);
        assert_eq!(idx.collect_garbage().unwrap(), 0);
        assert_eq!(idx.heal().unwrap(), 0, "what is in use stays");
        assert_eq!(idx.search_dense(&unit(0), 1).len(), 1);
    }

    #[test]
    fn a_huge_document_is_cut_at_the_cap_and_on_character_boundaries() {
        let cut = passages(&format!("T\n\n{}", "é".repeat(100_000)));
        assert_eq!(cut.len(), MAX_PASSAGES);
        assert!(cut.iter().all(|p| p.len() <= PASSAGE_CHARS + 8));
    }

    /// An edit committed to the database whose vector file save never
    /// happened (a crash, a locked file) is rebuilt on the next open, though
    /// the file still holds the same keys.
    #[test]
    fn an_unsaved_vector_edit_is_rebuilt_on_open() {
        let dir = tempfile::tempdir().unwrap();
        let mut idx = CorpusIndex::open(dir.path()).unwrap();
        index(&mut idx, "h1", unit(0));
        let file = vector_path(dir.path(), idx.model());
        let old = std::fs::read(&file).unwrap();
        index(&mut idx, "h2", unit(1));
        assert!(!idx.vectors_dirty(), "a saved pass clears the flag");
        let model = idx.model().to_string();
        drop(idx);

        // As a crash between the commit and the save leaves it.
        std::fs::write(&file, old).unwrap();
        let conn = Connection::open(dir.path().join(DB_FILE)).unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO meta (k, v) VALUES (?1, '1')",
            [dirty_key(&model)],
        )
        .unwrap();
        drop(conn);

        let idx = CorpusIndex::open(dir.path()).unwrap();
        let hits = idx.search_dense(&unit(1), 1);
        assert_eq!(hits.first().map(|h| h.0.as_str()), Some("note:a"));
        assert!(hits[0].1 > 0.9, "the edited vector, not the old one");
        assert!(!idx.vectors_dirty());
    }
}
