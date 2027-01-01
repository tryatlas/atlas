//! Search quality of the document index with a real model: does
//! `MemoryEngine::retrieve` find the document that answers a question, and
//! does it stay quiet when none does?
//!
//!   ATLAS_MINILM_DIR=<model dir> ATLAS_QUALITY_CORPUS=$PWD/docs \
//!     cargo test -p atlas-memory --test document_search -- --ignored --nocapture
//!
//! The corpus is this repository's own `docs/`: real prose of real lengths,
//! most of it longer than the model reads at once. Each query is a question
//! someone would ask, with the document (or documents) that answer it; the
//! `late` ones are answered far into a long document. Not part of CI, which
//! has no model; the floors below fail a change that makes search worse.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use atlas_memory::{CorpusDoc, MemoryEngine, MiniLmProvider};

/// `(question, documents that answer it)`.
const ANSWERED: &[(&str, &[&str])] = &[
    (
        "why can't I pick a built-in assistant any more",
        &["0032-", "0002-"],
    ),
    (
        "which branch should a pull request go into",
        &["0030-", "issue-tracker"],
    ),
    ("where are passwords for agents kept", &["0023-", "0020-"]),
    (
        "how does an assistant without web transport still get shared notes",
        &["0019-", "0020-"],
    ),
    (
        "what happens when two agents write opposite rules",
        &["0017-"],
    ),
    (
        "how do we know a saved fact is still true about the code",
        &["0018-"],
    ),
    ("why was semantic code lookup dropped", &["0021-"]),
    ("can I dismiss finished chats from the list", &["0028-"]),
    (
        "let one conversation look at a second repository",
        &["0029-"],
    ),
    (
        "how many colours do I need to define to make a theme",
        &["0022-", "0009-", "theme"],
    ),
    ("what stops a hung agent launch", &["0008-"]),
    (
        "oldest linux version the app runs on",
        &["linux-support", "glibc", "linux-release", "deb-dep"],
    ),
    (
        "change a keyboard shortcut",
        &["keybinding", "configuration"],
    ),
    (
        "who may a tool call act as in the company workspace",
        &["0014-", "agent-org"],
    ),
    (
        "why are search boosts not allowed to beat a match",
        &["0031-"],
    ),
];

/// Answered far past what the model reads of the document.
const LATE: &[(&str, &[&str])] = &[
    (
        "a session may not mark as wrong an entry that conflicts with its own",
        &["0017-"],
    ),
    (
        "squash merge orphaned commit decides nothing about a memory",
        &["0018-"],
    ),
    ("bridge ignores HTTP_PROXY for loopback", &["0019-"]),
];

/// About software, and still answered by nothing in the corpus.
const NEARBY: &[&str] = &[
    "which redis version does the cache need",
    "how are invoices emailed to customers",
    "postgres connection pool size in production",
    "how do I run the android app on a phone",
    "graphql schema for the product catalogue",
    "which machine learning framework trains our recommendation model",
];

/// Nothing in the corpus answers these.
const UNANSWERED: &[&str] = &[
    "best recipe for sourdough bread",
    "flight times from Dhaka to Singapore",
    "how to train for a marathon",
    "kubernetes ingress certificate renewal",
    "who won the world cup in 1998",
    "treating a sprained ankle",
];

fn docs(root: &Path) -> Vec<CorpusDoc> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|x| x == "md") {
                out.push(path);
            }
        }
    }
    let mut paths = Vec::new();
    walk(root, &mut paths);
    paths.sort();
    paths
        .into_iter()
        .map(|p| {
            let body = std::fs::read_to_string(&p).unwrap();
            let title = body
                .lines()
                .find_map(|l| l.strip_prefix("# "))
                .unwrap_or("untitled")
                .to_string();
            let text = format!("{title}\n\n{body}");
            CorpusDoc {
                id: format!("note:{}", p.file_name().unwrap().to_string_lossy()),
                content_hash: blake3::hash(text.as_bytes()).to_hex().to_string(),
                text,
                corpus: "note".into(),
            }
        })
        .collect()
}

#[test]
#[ignore = "document search quality; needs ATLAS_MINILM_DIR and ATLAS_QUALITY_CORPUS"]
fn questions_find_the_document_that_answers_them() {
    let model = std::env::var("ATLAS_MINILM_DIR").expect("set ATLAS_MINILM_DIR to a model dir");
    let embedder = atlas_embed::Embedder::load(Path::new(&model)).expect("load the model");
    let provider = MiniLmProvider::new(
        Arc::new(embedder),
        Path::new(&model).file_name().unwrap().to_string_lossy(),
    );
    let tmp = tempfile::tempdir().unwrap();
    // Nothing promoted on this machine may answer.
    std::env::set_var("ATLAS_GLOBAL_MEMORY_DIR", tmp.path().join("no-global"));
    // `ATLAS_QUALITY_DIR` keeps the index between runs, to tune ranking
    // without embedding everything again.
    let root =
        std::env::var("ATLAS_QUALITY_DIR").map_or_else(|_| tmp.path().to_path_buf(), PathBuf::from);
    let engine = Arc::new(MemoryEngine::open(root));
    let corpus = std::env::var("ATLAS_QUALITY_CORPUS").expect("set it to this repository's docs/");
    let corpus = docs(Path::new(&corpus));
    let rt = tokio::runtime::Runtime::new().unwrap();
    let started = std::time::Instant::now();
    if !engine.index_params_match(&provider) {
        engine
            .reset_index(provider.provider_name(), provider.dim())
            .unwrap();
    }
    rt.block_on(engine.index_corpus(&corpus, &provider))
        .unwrap();
    eprintln!(
        "{} documents indexed in {:?}",
        corpus.len(),
        started.elapsed()
    );

    let ask = |q: &str| rt.block_on(engine.retrieve(q, 6, Some(&provider)));
    let found = |set: &[(&str, &[&str])], name: &str| -> f64 {
        let (mut first, mut any) = (0, 0);
        for (q, want) in set {
            let got = ask(q);
            let rank = got
                .iter()
                .position(|d| want.iter().any(|w| d.id.contains(w)));
            first += usize::from(rank == Some(0));
            any += usize::from(rank.is_some());
            if rank != Some(0) {
                let ids: Vec<&str> = got.iter().map(|d| d.id.as_str()).collect();
                eprintln!("  {name}: {q:?} rank {rank:?} in {ids:?}");
            }
        }
        let n = set.len();
        eprintln!("{name}: first {first}/{n}, in six {any}/{n}");
        any as f64 / n as f64
    };
    let answered = found(ANSWERED, "answered");
    let late = found(LATE, "late");
    let noise: usize = NEARBY
        .iter()
        .chain(UNANSWERED)
        .map(|q| {
            let got = ask(q);
            for d in &got {
                eprintln!("  noise: {q:?} -> {}", d.id);
            }
            usize::from(!got.is_empty())
        })
        .sum();
    let asked = NEARBY.len() + UNANSWERED.len();
    eprintln!("unanswered: {noise}/{asked} got something");
    // Measured with all-MiniLM-L6-v2 on 2026-12-27: 12/15, 3/3 and 4/12 (and
    // 9/15 with one vector per document and no relevant cosine).
    assert!(answered >= 0.7, "answered {answered}");
    assert!(late >= 0.99, "late {late}");
    assert!(noise * 2 <= asked, "noise {noise}/{asked}");
}
