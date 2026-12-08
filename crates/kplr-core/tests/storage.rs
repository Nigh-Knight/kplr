use async_trait::async_trait;
use futures::executor::block_on;
use kplr_core::*;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
};

#[derive(Default)]
struct Memory {
    objects: RefCell<BTreeMap<String, (Vec<u8>, u64)>>,
    sequence: Cell<u64>,
    fail_put: Cell<bool>,
    conflict_catalog: Cell<bool>,
    fail_delete_after: Cell<Option<usize>>,
    offline: Cell<bool>,
    unavailable_once: Cell<bool>,
    catalog_swap_after_reads: RefCell<Option<(usize, Vec<u8>)>>,
    allocate_ids: Cell<bool>,
    invalid_allocation: Cell<bool>,
    allocated: RefCell<Vec<String>>,
    allocation_suffix: RefCell<String>,
}
#[async_trait(?Send)]
impl ObjectStore for Memory {
    async fn allocate_key(&self, suggested: &str) -> Result<String> {
        if self.invalid_allocation.get() {
            return Ok("../unsafe".into());
        }
        if !self.allocate_ids.get() {
            return Ok(suggested.into());
        }
        let key = format!(
            "objects/native-{}-{}",
            self.allocated.borrow().len(),
            self.allocation_suffix.borrow()
        );
        self.allocated.borrow_mut().push(key.clone());
        Ok(key)
    }
    async fn get(&self, key: &str) -> Result<StoredObject> {
        if self.offline.get() {
            return Err(Error::Unauthorized);
        }
        let result = self
            .objects
            .borrow()
            .get(key)
            .map(|(b, v)| StoredObject {
                bytes: b.clone(),
                etag: format!("\"{v}\""),
            })
            .ok_or(Error::NotFound);
        if key == "catalog.enc" {
            let mut swap = self.catalog_swap_after_reads.borrow_mut();
            if let Some((reads, _)) = swap.as_mut() {
                *reads -= 1;
                if *reads == 0 {
                    let (_, bytes) = swap.take().unwrap();
                    let version = self.sequence.get() + 1;
                    self.sequence.set(version);
                    self.objects
                        .borrow_mut()
                        .insert(key.into(), (bytes, version));
                }
            }
        }
        result
    }
    async fn put(&self, key: &str, bytes: Vec<u8>, condition: PutCondition) -> Result<String> {
        if self.offline.get() {
            return Err(Error::Unauthorized);
        }
        if self.fail_put.replace(false) {
            return Err(Error::Quota);
        }
        if self.unavailable_once.replace(false) {
            return Err(Error::Unavailable);
        }
        if key == "catalog.enc" && self.conflict_catalog.replace(false) {
            return Err(Error::Conflict);
        }
        let mut objects = self.objects.borrow_mut();
        match condition {
            PutCondition::Absent if objects.contains_key(key) => return Err(Error::Conflict),
            PutCondition::Match(v)
                if objects
                    .get(key)
                    .is_none_or(|(_, n)| format!("\"{n}\"") != v) =>
            {
                return Err(Error::Conflict)
            }
            _ => {}
        }
        let version = self.sequence.get() + 1;
        self.sequence.set(version);
        objects.insert(key.into(), (bytes, version));
        Ok(format!("\"{version}\""))
    }
    async fn delete(&self, key: &str) -> Result<()> {
        if let Some(n) = self.fail_delete_after.get() {
            if n == 0 {
                self.fail_delete_after.set(None);
                return Err(Error::Unavailable);
            }
            self.fail_delete_after.set(Some(n - 1));
        }
        self.objects
            .borrow_mut()
            .remove(key)
            .map(|_| ())
            .ok_or(Error::NotFound)
    }
}
fn fixture() -> (Engine, Vec<Rc<Memory>>, [u8; 32]) {
    let stores: Vec<_> = (0..4)
        .map(|i| {
            let store = Rc::new(Memory::default());
            *store.allocation_suffix.borrow_mut() = format!("p{i}");
            store
        })
        .collect();
    let key = generate_key();
    let engine = engine_with(&stores, key);
    (engine, stores, key)
}
fn engine_with(stores: &[Rc<Memory>], key: [u8; 32]) -> Engine {
    Engine::new(
        key,
        stores
            .iter()
            .enumerate()
            .map(|(i, s)| StoreHandle {
                id: format!("p{i}"),
                label: format!("test {i}"),
                failure_domain: format!("simulated-{i}"),
                store: s.clone(),
            })
            .collect(),
        "p0".into(),
        Some("p1".into()),
    )
    .unwrap()
}
fn bytes(n: usize) -> Vec<u8> {
    (0..n).map(|i| ((i * 31) % 251) as u8).collect()
}

#[test]
fn encrypted_multichunk_missing_corrupt_exact_recovery_and_health() {
    block_on(async {
        let (e, s, key) = fixture();
        e.initialize().await.unwrap();
        let original = bytes(CHUNK_BYTES + 77);
        let id = e
            .upload("synthetic.bin".into(), &original, Policy::default())
            .await
            .unwrap();
        assert_eq!(e.snapshot().await.unwrap().files[0].health, "unknown");
        let cat = e.snapshot().await.unwrap();
        let shard = &cat.files[0].chunks[0].shards[0];
        s[0].objects.borrow_mut().remove(&shard.key);
        let shard = &cat.files[0].chunks[1].shards[1];
        s[1].objects.borrow_mut().get_mut(&shard.key).unwrap().0[0] ^= 1;
        assert_eq!(e.download(&id).await.unwrap(), original);
        let verified = e.verify(&id).await.unwrap();
        assert!(verified.recoverable);
        assert_eq!(verified.available, 4);
        assert_eq!(e.snapshot().await.unwrap().files[0].health, "degraded");
        assert!(engine_with(&s, generate_key()).snapshot().await.is_err());
        assert_eq!(engine_with(&s, key).download(&id).await.unwrap(), original);
        let second = &cat.files[0].chunks[0].shards[1];
        s[1].objects.borrow_mut().remove(&second.key);
        assert!(e.download(&id).await.is_err());
        assert!(!e.verify(&id).await.unwrap().recoverable);
    });
}
#[test]
fn provider_native_keys_are_persisted_and_rotation_does_not_reallocate_on_retry() {
    block_on(async {
        let (e, stores, key) = fixture();
        for store in &stores {
            store.allocate_ids.set(true);
        }
        e.initialize().await.unwrap();
        let id = e
            .upload("ids".into(), b"bytes", Policy::default())
            .await
            .unwrap();
        assert_eq!(
            e.snapshot().await.unwrap().files[0].chunks[0].shards[0].key,
            "objects/native-0-p0"
        );
        let job = e.schedule_rotation(&id, "p3", 0, false).await.unwrap();
        assert_eq!(stores[3].allocated.borrow().len(), 1);
        stores[3].fail_put.set(true);
        e.run_jobs(0).await.unwrap();
        e.retry_job(&job).await.unwrap();
        for _ in 0..4 {
            engine_with(&stores, key).run_jobs(0).await.unwrap();
        }
        assert_eq!(stores[3].allocated.borrow().len(), 1);
        assert_eq!(e.download(&id).await.unwrap(), b"bytes");
        stores[0].invalid_allocation.set(true);
        assert!(matches!(
            e.upload("unsafe".into(), b"x", Policy::default()).await,
            Err(Error::Integrity)
        ));
        assert_eq!(e.snapshot().await.unwrap().files.len(), 1);
    });
}
#[test]
fn policies_empty_plain_single_and_limits() {
    block_on(async {
        let (e, _, _) = fixture();
        e.initialize().await.unwrap();
        for redundancy in [Redundancy::Single, Redundancy::Resilient] {
            for confidentiality in [Confidentiality::Plain, Confidentiality::Encrypted] {
                for data in [vec![], vec![0, 255, 3]] {
                    let id = e
                        .upload(
                            "empty-or-small".into(),
                            &data,
                            Policy {
                                redundancy: redundancy.clone(),
                                confidentiality: confidentiality.clone(),
                                ..Policy::default()
                            },
                        )
                        .await
                        .unwrap();
                    assert_eq!(e.download(&id).await.unwrap(), data);
                }
            }
        }
        assert!(e
            .upload("../bad".into(), b"", Policy::default())
            .await
            .is_err());
        assert!(e
            .upload(
                "large".into(),
                &vec![0; MAX_FILE_BYTES + 1],
                Policy::default()
            )
            .await
            .is_err());
        assert!(e
            .upload(
                "not-enough".into(),
                b"x",
                Policy {
                    placement: vec!["p0".into()],
                    ..Policy::default()
                }
            )
            .await
            .is_err());
    });
}
#[test]
fn same_provider_checkpoint_is_not_independent_and_restores_only_missing_primary() {
    block_on(async {
        let (e, s, _) = fixture();
        e.initialize().await.unwrap();
        let id = e
            .upload("checkpoint".into(), b"preserve", Policy::default())
            .await
            .unwrap();
        e.checkpoint_catalog().await.unwrap();
        let cat = e.snapshot().await.unwrap();
        assert!(cat.checkpoint_at_ms.is_some());
        assert!(cat.recovery_copy_at_ms.is_none());
        assert!(matches!(e.restore_checkpoint().await, Err(Error::Conflict)));
        let old = s[0]
            .objects
            .borrow()
            .get("recovery/catalog.enc")
            .unwrap()
            .0
            .clone();
        s[0].objects.borrow_mut().get_mut("catalog.enc").unwrap().0[0] ^= 1;
        assert!(e.checkpoint_catalog().await.is_err());
        assert_eq!(
            s[0].objects.borrow().get("recovery/catalog.enc").unwrap().0,
            old
        );
        assert!(matches!(e.restore_checkpoint().await, Err(Error::Conflict)));
        s[0].objects.borrow_mut().remove("catalog.enc");
        e.restore_checkpoint().await.unwrap();
        assert_eq!(e.download(&id).await.unwrap(), b"preserve");
        assert_eq!(e.snapshot().await.unwrap().files[0].health, "unknown");
    });
}
#[test]
fn diagnostic_reports_are_bounded_count_only_and_shared_between_clients() {
    block_on(async {
        let (e, s, key) = fixture();
        e.initialize().await.unwrap();
        e.upload(
            "PRIVATE_FILENAME_DO_NOT_REPORT".into(),
            b"PRIVATE_CONTENT",
            Policy::default(),
        )
        .await
        .unwrap();
        for _ in 0..23 {
            e.record_diagnostic_report().await.unwrap();
        }
        let other = engine_with(&s, key);
        let cat = other.snapshot().await.unwrap();
        assert_eq!(cat.reports.len(), 20);
        assert_eq!(cat.reports[0].files, 1);
        let redacted = other.diagnostics().await.unwrap().to_string();
        assert!(!redacted.contains("PRIVATE_FILENAME"));
        assert!(!redacted.contains("PRIVATE_CONTENT"));
        assert!(!redacted.contains(&hex_key(&key)));
    });
}
#[test]
fn new_uploads_enforce_replaceability_threshold_without_weakening_policy() {
    block_on(async {
        let (e, _, _) = fixture();
        e.initialize().await.unwrap();
        for score in [50, 80, 100] {
            let result = e
                .upload(
                    "threshold".into(),
                    b"x",
                    Policy {
                        importance: Importance::new(score).unwrap(),
                        replaceable: true,
                        ..Policy::default()
                    },
                )
                .await;
            assert!(matches!(result, Err(Error::Invalid(_))));
        }
        let id = e
            .upload(
                "replaceable".into(),
                b"x",
                Policy {
                    importance: Importance::new(49).unwrap(),
                    replaceable: true,
                    ..Policy::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(e.download(&id).await.unwrap(), b"x");
        let policy = &e.snapshot().await.unwrap().files[0].policy;
        assert_eq!(policy.confidentiality, Confidentiality::Encrypted);
        assert_eq!(policy.redundancy, Redundancy::Resilient);
    });
}
#[test]
fn conflict_does_not_lose_prior_catalog_or_delete_accepted_objects() {
    block_on(async {
        let (e, s, _) = fixture();
        e.initialize().await.unwrap();
        let first = e
            .upload("keep".into(), b"keep", Policy::default())
            .await
            .unwrap();
        s[0].conflict_catalog.set(true);
        assert!(matches!(
            e.upload("conflict".into(), b"new", Policy::default()).await,
            Err(Error::Conflict)
        ));
        assert_eq!(e.snapshot().await.unwrap().files.len(), 1);
        assert_eq!(e.download(&first).await.unwrap(), b"keep");
        assert!(matches!(e.initialize().await, Err(Error::Conflict)));
    });
}
#[test]
fn rotation_restarts_at_each_transition_and_preserves_independent_recovery() {
    block_on(async {
        let (e, s, key) = fixture();
        e.initialize().await.unwrap();
        let original = bytes(CHUNK_BYTES + 123);
        let id = e
            .upload("rotate".into(), &original, Policy::default())
            .await
            .unwrap();
        let before = e.snapshot().await.unwrap();
        let old = before.files[0].chunks[0].shards[0].key.clone();
        let job = e.schedule_rotation(&id, "p3", 100, true).await.unwrap();
        assert_eq!(e.run_jobs(99).await.unwrap(), 0);
        for state in [
            JobState::Copied,
            JobState::Verified,
            JobState::Published,
            JobState::Complete,
        ] {
            let restarted = engine_with(&s, key);
            assert_eq!(restarted.run_jobs(100).await.unwrap(), 1);
            let cat = restarted.snapshot().await.unwrap();
            assert_eq!(cat.jobs.iter().find(|j| j.id == job).unwrap().state, state);
            assert_eq!(restarted.download(&id).await.unwrap(), original);
            if state != JobState::Complete {
                assert!(s[0].objects.borrow().contains_key(&old));
            }
        }
        assert!(!s[0].objects.borrow().contains_key(&old));
        s[0].objects.borrow_mut().remove("catalog.enc");
        e.restore_catalog().await.unwrap();
        assert_eq!(e.download(&id).await.unwrap(), original);
        assert_eq!(e.snapshot().await.unwrap().jobs[0].state, JobState::Failed);
        assert!(e.retry_job(&job).await.is_err());
    });
}
#[test]
fn concurrent_publication_cannot_skip_recovery_backup_before_retirement() {
    block_on(async {
        let (e, s, _) = fixture();
        e.initialize().await.unwrap();
        let id = e
            .upload("race".into(), b"only test bytes", Policy::default())
            .await
            .unwrap();
        let old = e.snapshot().await.unwrap().files[0].chunks[0].shards[0]
            .key
            .clone();
        e.schedule_rotation(&id, "p3", 0, true).await.unwrap();
        e.run_jobs(0).await.unwrap();
        e.run_jobs(0).await.unwrap();
        let verified = s[0].objects.borrow()["catalog.enc"].0.clone();
        e.run_jobs(0).await.unwrap();
        let published = s[0].objects.borrow()["catalog.enc"].0.clone();
        s[0].objects.borrow_mut().get_mut("catalog.enc").unwrap().0 = verified;
        // run_jobs reads retry candidates, job list, then advance's initial snapshot.
        // Publish concurrently immediately after that last read, before its reload.
        *s[0].catalog_swap_after_reads.borrow_mut() = Some((3, published));
        assert!(matches!(e.run_jobs(0).await, Err(Error::Conflict)));
        assert!(s[0].objects.borrow().contains_key(&old));
        assert!(!s[1].objects.borrow().contains_key("recovery/catalog.enc"));
        e.run_jobs(0).await.unwrap();
        assert!(s[1].objects.borrow().contains_key("recovery/catalog.enc"));
        assert!(!s[0].objects.borrow().contains_key(&old));
        assert_eq!(e.download(&id).await.unwrap(), b"only test bytes");
    });
}
#[test]
fn failed_copy_and_partial_retirement_retry_safely() {
    block_on(async {
        let (e, s, _) = fixture();
        e.initialize().await.unwrap();
        let data = bytes(CHUNK_BYTES + 1);
        let id = e
            .upload("retry".into(), &data, Policy::default())
            .await
            .unwrap();
        let job = e.schedule_rotation(&id, "p3", 0, true).await.unwrap();
        s[3].fail_put.set(true);
        assert_eq!(e.run_jobs(0).await.unwrap(), 0);
        assert_eq!(
            e.snapshot().await.unwrap().jobs[0].last_error.as_deref(),
            Some("quota")
        );
        assert_eq!(e.download(&id).await.unwrap(), data);
        e.retry_job(&job).await.unwrap();
        for _ in 0..3 {
            e.run_jobs(0).await.unwrap();
        }
        s[0].fail_delete_after.set(Some(1));
        e.run_jobs(0).await.unwrap();
        assert_eq!(e.snapshot().await.unwrap().jobs[0].state, JobState::Failed);
        assert_eq!(e.download(&id).await.unwrap(), data);
        e.retry_job(&job).await.unwrap();
        e.run_jobs(0).await.unwrap();
        assert_eq!(
            e.snapshot().await.unwrap().jobs[0].state,
            JobState::Complete
        );
    });
}
#[test]
fn failed_publication_never_retires_and_corrupt_destination_is_blocked() {
    block_on(async {
        let (e, s, _) = fixture();
        e.initialize().await.unwrap();
        let id = e
            .upload("safe".into(), b"keep me", Policy::default())
            .await
            .unwrap();
        e.schedule_rotation(&id, "p3", 0, true).await.unwrap();
        e.run_jobs(0).await.unwrap();
        e.run_jobs(0).await.unwrap();
        s[0].conflict_catalog.set(true);
        assert!(matches!(e.run_jobs(0).await, Err(Error::Conflict)));
        let cat = e.snapshot().await.unwrap();
        let m = &cat.jobs[0].moves[0];
        assert!(s[0].objects.borrow().contains_key(&m.old_key));
        s[3].objects.borrow_mut().get_mut(&m.new_key).unwrap().0[0] ^= 1;
        e.run_jobs(0).await.unwrap();
        assert_eq!(e.snapshot().await.unwrap().jobs[0].state, JobState::Failed);
        assert_eq!(e.download(&id).await.unwrap(), b"keep me");
    });
}
#[test]
fn recovery_copy_is_explicit_and_diagnostics_exclude_secrets_and_names() {
    block_on(async {
        let (e, s, key) = fixture();
        e.initialize().await.unwrap();
        let id = e
            .upload(
                "PRIVATE-name.txt".into(),
                b"PRIVATE CONTENT",
                Policy::default(),
            )
            .await
            .unwrap();
        e.backup_catalog().await.unwrap();
        assert!(e.snapshot().await.unwrap().recovery_copy_at_ms.is_some());
        assert!(matches!(e.restore_catalog().await, Err(Error::Conflict)));
        for i in 0..205 {
            e.rename(&id, format!("private-{i}")).await.unwrap();
        }
        let exported = e.diagnostics().await.unwrap().to_string();
        assert!(!exported.contains("private-"));
        assert!(!exported.contains("PRIVATE"));
        assert!(!exported.contains(&hex_key(&key)));
        assert!(!exported.contains("objects/"));
        assert_eq!(e.snapshot().await.unwrap().events.len(), 200);
        s[0].objects.borrow_mut().remove("catalog.enc");
        e.restore_catalog().await.unwrap();
        assert_eq!(e.download(&id).await.unwrap(), b"PRIVATE CONTENT");
    });
}
#[test]
fn transient_jobs_retry_automatically_only_after_durable_backoff() {
    block_on(async {
        let (e, s, _) = fixture();
        e.initialize().await.unwrap();
        let id = e
            .upload("retry-clock".into(), b"retry", Policy::default())
            .await
            .unwrap();
        e.schedule_rotation(&id, "p3", 0, false).await.unwrap();
        s[3].unavailable_once.set(true);
        assert_eq!(e.run_jobs(0).await.unwrap(), 0);
        let due = e.snapshot().await.unwrap().jobs[0].next_retry_ms.unwrap();
        assert_eq!(e.run_jobs(due - 1).await.unwrap(), 0);
        assert_eq!(e.run_jobs(due).await.unwrap(), 1);
        assert_eq!(e.snapshot().await.unwrap().jobs[0].state, JobState::Copied);
    });
}

#[test]
fn sharing_is_explicit_and_canonical_bytes_and_catalog_never_change() {
    struct External {
        received: RefCell<Vec<u8>>,
    }
    #[async_trait(?Send)]
    impl SharingProvider for External {
        async fn export(&self, _name: &str, bytes: &[u8], _seconds: u32) -> Result<ShareReceipt> {
            *self.received.borrow_mut() = bytes.to_vec();
            Ok(ShareReceipt {
                provider: "test-external".into(),
                url: "https://share.invalid/synthetic".into(),
                expires_at_ms: now_ms() + 60000,
                preview_verified: false,
            })
        }
    }
    block_on(async {
        let (e, s, _) = fixture();
        e.initialize().await.unwrap();
        let id = e
            .upload("export.bin".into(), b"synthetic export", Policy::default())
            .await
            .unwrap();
        let before = s
            .iter()
            .map(|s| s.objects.borrow().clone())
            .collect::<Vec<_>>();
        let provider = External {
            received: RefCell::new(vec![]),
        };
        assert!(e.share(&id, &provider, 3600, false).await.is_err());
        assert!(provider.received.borrow().is_empty());
        assert!(
            !e.share(&id, &provider, 3600, true)
                .await
                .unwrap()
                .preview_verified
        );
        assert_eq!(*provider.received.borrow(), b"synthetic export");
        assert_eq!(
            before,
            s.iter()
                .map(|s| s.objects.borrow().clone())
                .collect::<Vec<_>>()
        );
    });
}

#[test]
fn unauthorized_is_not_a_green_provider_check() {
    block_on(async {
        let (e, s, _) = fixture();
        e.initialize().await.unwrap();
        let id = e
            .upload("auth".into(), b"x", Policy::default())
            .await
            .unwrap();
        s[1].offline.set(true);
        s[2].offline.set(true);
        assert!(!e.verify(&id).await.unwrap().recoverable);
        s[1].offline.set(false);
        s[2].offline.set(false);
        assert!(e.verify(&id).await.unwrap().recoverable);
    });
}
