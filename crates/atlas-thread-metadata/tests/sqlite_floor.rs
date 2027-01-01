//! The bundled SQLite must carry the WAL-reset corruption fix.
//!
//! SQLite 3.51.3 fixed a bug that can corrupt a WAL database
//! (<https://www.sqlite.org/wal.html#the_wal_reset_bug>). Four Atlas crates
//! reach SQLite through `rusqlite` with `bundled` (`atlas-thread-metadata`,
//! `atlas-checkpoint`, `atlas-comms`, `src-tauri`), and `links = "sqlite3"`
//! allows one `libsqlite3-sys` in the graph, so the version any one of them
//! links is the version all of them link: one assertion covers the workspace.
//! It sits in the app-owned thread-metadata store (ADR-0001) because that is
//! the crate whose data loss the fix would actually be about.
//!
//! This is the runtime check against the linked library, so it cannot be
//! satisfied by a manifest edit that fails to take effect.
//! `tests/cargo-workspace.test.ts` guards the resolution side (one `rusqlite`
//! requirement across every manifest).

/// `3.51.3` in SQLite's `SQLITE_VERSION_NUMBER` encoding: `major*1_000_000 +
/// minor*1_000 + patch`.
const WAL_FIX_FLOOR: i32 = 3_051_003;

#[test]
fn bundled_sqlite_has_the_wal_reset_fix() {
    let linked = rusqlite::version_number();
    assert!(
        linked >= WAL_FIX_FLOOR,
        "bundled SQLite is {} ({}), below 3.51.3, the first with the WAL-reset fix \
         ({WAL_FIX_FLOOR}). Bump `rusqlite` in the four manifests that declare \
         it; see #39.",
        rusqlite::version(),
        linked,
    );
}
