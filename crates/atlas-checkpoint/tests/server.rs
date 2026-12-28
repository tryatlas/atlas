//! A Project syncs to the server it was bound on, and nowhere else.

use atlas_checkpoint::model::{Binding, ProjectMode};
use atlas_checkpoint::{
    bind, may_send, Capture, Parked, Sender, SessionKey, Source, Store, SyncState,
};

const PROJECT: &str = "ws-local";
const HOME: &str = "http://localhost:8000";

struct Fixture {
    dir: tempfile::TempDir,
    store: Store,
}

impl Fixture {
    /// A Local Project with something recorded.
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(dir.path().join(".atlas")).unwrap();
        bind(&store, PROJECT, dir.path(), ProjectMode::Local).unwrap();
        Capture::new(&mut store, ProjectMode::Local)
            .record_prompt(
                &SessionKey {
                    workspace_id: PROJECT.into(),
                    source: Source::Acp,
                    native_session_id: "s1".into(),
                },
                "Add rate limiting",
                1,
                None,
                None,
                None,
            )
            .unwrap();
        Self { dir, store }
    }

    fn bind_to(&self, server: Option<&str>, org: &str, remote: &str) -> i64 {
        self.store
            .bind_to_server(PROJECT, server, org, "slug", remote)
            .unwrap()
    }

    fn binding(&self) -> Binding {
        self.store.binding().unwrap().unwrap()
    }

    fn atlas_dir(&self) -> std::path::PathBuf {
        self.dir.path().join(".atlas")
    }

    fn may_send(&self, server: Option<&str>, orgs: Option<&[&str]>) -> Result<(), Parked> {
        let orgs: Option<Vec<String>> =
            orgs.map(|orgs| orgs.iter().map(ToString::to_string).collect());
        may_send(
            &self.atlas_dir(),
            &self.binding(),
            &Sender {
                server,
                organisations: orgs.as_deref(),
            },
        )
    }

    fn mark_all_sent(&self) {
        for artifact in self
            .store
            .pending_artifacts(PROJECT, "w", "o", 100, 1 << 20)
            .unwrap()
        {
            self.store.mark_sent(&artifact).unwrap();
        }
        assert_eq!(self.in_state(SyncState::Pending), 0);
        assert!(self.in_state(SyncState::Sent) > 0);
    }

    fn in_state(&self, state: SyncState) -> i64 {
        self.store.row_count_in_state(PROJECT, state).unwrap()
    }
}

#[test]
fn a_project_is_sent_only_to_its_own_server() {
    let f = Fixture::new();
    f.bind_to(Some(HOME), "org-1", "ws_1");

    assert_eq!(f.may_send(Some(HOME), Some(&["org-1"])), Ok(()));
    // Atlas Cloud claiming the same organisation id changes nothing.
    assert_eq!(
        f.may_send(None, Some(&["org-1"])),
        Err(Parked::OtherServer {
            home: Some(HOME.into())
        })
    );
    assert!(f
        .may_send(Some("http://localhost:9000"), Some(&["org-1"]))
        .is_err());
}

#[test]
fn a_project_with_no_record_belongs_to_atlas_cloud() {
    let f = Fixture::new();
    f.store
        .promote_to_cloud(PROJECT, "org-1", "slug", Some("ws_1"))
        .unwrap();
    assert!(!f.atlas_dir().join("server.json").exists());

    assert_eq!(f.may_send(None, Some(&["org-1"])), Ok(()));
    assert_eq!(
        f.may_send(Some(HOME), Some(&["org-1"])),
        Err(Parked::OtherServer { home: None })
    );
}

#[test]
fn unknown_organisations_wait_and_other_ones_park() {
    let f = Fixture::new();
    f.bind_to(Some(HOME), "org-1", "ws_1");
    assert_eq!(f.may_send(Some(HOME), None), Err(Parked::Waiting));
    assert_eq!(f.may_send(Some(HOME), Some(&[])), Err(Parked::NotAMember));
    assert_eq!(
        f.may_send(Some(HOME), Some(&["org-2"])),
        Err(Parked::NotAMember)
    );
}

#[test]
fn an_unreadable_record_is_never_taken_for_atlas_cloud() {
    let f = Fixture::new();
    f.bind_to(Some(HOME), "org-1", "ws_1");
    std::fs::write(f.atlas_dir().join("server.json"), "{").unwrap();
    for server in [None, Some(HOME)] {
        assert_eq!(f.may_send(server, Some(&["org-1"])), Err(Parked::Unclear));
    }
}

/// A crash between the two writes of a bind: the record names the new Project,
/// the binding the old one. Parked, and binding again sends everything.
#[test]
fn a_half_finished_bind_parks_until_it_is_done_again() {
    let f = Fixture::new();
    f.bind_to(Some(HOME), "org-1", "ws_1");
    f.mark_all_sent();
    std::fs::write(
        f.atlas_dir().join("server.json"),
        format!(r#"{{"url":"{HOME}","workspaceId":"ws_2"}}"#),
    )
    .unwrap();
    assert_eq!(
        f.may_send(Some(HOME), Some(&["org-1"])),
        Err(Parked::Unclear)
    );

    assert!(f.bind_to(Some(HOME), "org-1", "ws_2") > 0);
    assert_eq!(f.in_state(SyncState::Sent), 0);
    assert_eq!(f.may_send(Some(HOME), Some(&["org-1"])), Ok(()));
}

#[test]
fn another_server_is_sent_the_whole_history_and_the_same_one_is_not() {
    let f = Fixture::new();
    f.store
        .promote_to_cloud(PROJECT, "org-1", "slug", Some("ws_1"))
        .unwrap();
    f.mark_all_sent();
    f.store.set_import_approved(true).unwrap();

    // The same place again: nothing to send twice.
    f.bind_to(None, "org-1", "ws_1");
    assert_eq!(f.in_state(SyncState::Pending), 0);

    // A self-hosted one has none of it, even were it to answer the same id.
    f.store.set_import_approved(true).unwrap();
    assert!(f.bind_to(Some(HOME), "org-1", "ws_1") > 0);
    assert_eq!(f.in_state(SyncState::Sent), 0);
    assert!(!f.binding().import_approved, "other people, asked again");
}

#[test]
fn a_project_kept_local_in_between_still_owes_the_new_server_everything() {
    let f = Fixture::new();
    f.bind_to(None, "org-1", "ws_1");
    f.mark_all_sent();
    bind(&f.store, PROJECT, f.dir.path(), ProjectMode::Local).unwrap();

    f.bind_to(Some(HOME), "org-9", "ws_9");
    assert_eq!(f.in_state(SyncState::Sent), 0);
    assert!(f.in_state(SyncState::Pending) > 0);
}
