use crate::{
    crypto::{hash, open, seal},
    *,
};
use reed_solomon_erasure::galois_8::ReedSolomon;
use std::collections::{BTreeMap, BTreeSet};
use zeroize::Zeroizing;

const CATALOG: &str = "catalog.enc";
const BACKUP: &str = "recovery/catalog.enc";
const CATALOG_AAD: &[u8] = b"kplr:catalog:v1";

pub struct Engine {
    key: Zeroizing<[u8; 32]>,
    stores: BTreeMap<String, StoreHandle>,
    primary: String,
    recovery: Option<String>,
}
impl Engine {
    pub fn new(
        key: [u8; 32],
        stores: Vec<StoreHandle>,
        primary: String,
        recovery: Option<String>,
    ) -> Result<Self> {
        if stores.is_empty()
            || stores
                .iter()
                .any(|s| !valid_id(&s.id) || s.failure_domain.is_empty())
        {
            return Err(Error::Invalid(
                "providers require unique safe IDs and explicit failure domains".into(),
            ));
        }
        let count = stores.len();
        let stores: BTreeMap<_, _> = stores.into_iter().map(|s| (s.id.clone(), s)).collect();
        if count != stores.len()
            || !stores.contains_key(&primary)
            || recovery
                .as_ref()
                .is_some_and(|r| !stores.contains_key(r) || r == &primary)
        {
            return Err(Error::Invalid(
                "invalid primary/recovery provider configuration".into(),
            ));
        }
        Ok(Self {
            key: Zeroizing::new(key),
            stores,
            primary,
            recovery,
        })
    }
    fn store(&self, id: &str) -> Result<&dyn ObjectStore> {
        self.stores
            .get(id)
            .map(|s| s.store.as_ref())
            .ok_or_else(|| Error::Invalid("referenced provider is not connected".into()))
    }
    pub async fn initialize(&self) -> Result<()> {
        let mut catalog = Catalog::default();
        event(&mut catalog, "info", "vault_initialized", None);
        self.save(&catalog, PutCondition::Absent).await
    }
    async fn load(&self) -> Result<(Catalog, String)> {
        let object = self.store(&self.primary)?.get(CATALOG).await?;
        let catalog = self.decode_catalog(&object.bytes)?;
        if object.etag.is_empty() {
            return Err(Error::Integrity);
        }
        Ok((catalog, object.etag))
    }
    fn decode_catalog(&self, bytes: &[u8]) -> Result<Catalog> {
        if bytes.len() > MAX_CATALOG_BYTES {
            return Err(Error::Integrity);
        }
        let plain = Zeroizing::new(open(&self.key, CATALOG_AAD, bytes)?);
        let cat: Catalog = serde_json::from_slice(&plain).map_err(|_| Error::Integrity)?;
        validate_catalog(&cat)?;
        Ok(cat)
    }
    async fn save(&self, catalog: &Catalog, condition: PutCondition) -> Result<()> {
        validate_catalog(catalog)?;
        let plain = Zeroizing::new(serde_json::to_vec(catalog).map_err(|_| Error::Integrity)?);
        if plain.len() + 33 > MAX_CATALOG_BYTES {
            return Err(Error::Invalid(
                "catalog capacity reached; no metadata was overwritten".into(),
            ));
        }
        self.store(&self.primary)?
            .put(CATALOG, seal(&self.key, CATALOG_AAD, &plain)?, condition)
            .await?;
        Ok(())
    }
    async fn commit(&self, mut catalog: Catalog, etag: String) -> Result<()> {
        catalog.revision = catalog.revision.checked_add(1).ok_or(Error::Integrity)?;
        self.save(&catalog, PutCondition::Match(etag)).await
    }
    pub async fn snapshot(&self) -> Result<Catalog> {
        Ok(self.load().await?.0)
    }

    fn placement(&self, policy: &Policy) -> Result<Vec<String>> {
        let n = if policy.redundancy == Redundancy::Resilient {
            3
        } else {
            1
        };
        let candidates = if policy.placement.is_empty() {
            self.stores.keys().cloned().collect::<Vec<_>>()
        } else {
            policy.placement.clone()
        };
        let mut domains = BTreeSet::new();
        let mut selected = vec![];
        for id in candidates {
            let provider = self.stores.get(&id).ok_or_else(|| {
                Error::Invalid("policy references an unconnected provider".into())
            })?;
            if domains.insert(&provider.failure_domain) {
                selected.push(id);
            }
            if selected.len() == n {
                break;
            }
        }
        if selected.len() != n {
            return Err(Error::Invalid(format!(
                "this policy requires {n} connected independent failure domains"
            )));
        }
        Ok(selected)
    }
    pub async fn upload(&self, name: String, bytes: &[u8], policy: Policy) -> Result<String> {
        validate_name(&name)?;
        if policy.importance.score() >= 50 && policy.replaceable {
            return Err(Error::Invalid(
                "importance 50 or higher cannot be marked replaceable".into(),
            ));
        }
        if bytes.len() > MAX_FILE_BYTES {
            return Err(Error::Invalid(
                "first-release file limit is 32 MiB; original left untouched".into(),
            ));
        }
        let placements = self.placement(&policy)?;
        let (mut catalog, etag) = self.load().await?;
        let id = identifier();
        let mut chunks = vec![];
        // Empty files still have an authenticated envelope and real storage objects.
        let parts: Vec<_> = if bytes.is_empty() {
            vec![bytes]
        } else {
            bytes.chunks(CHUNK_BYTES).collect()
        };
        for (index, part) in parts.into_iter().enumerate() {
            let payload = if policy.confidentiality == Confidentiality::Encrypted {
                seal(&self.key, &aad(&id, index), part)?
            } else {
                part.to_vec()
            };
            let encoded_len = payload.len();
            let pieces = encode(&payload, &policy.redundancy)?;
            let mut shards = vec![];
            for (i, piece) in pieces.into_iter().enumerate() {
                let key = self
                    .store(&placements[i])?
                    .allocate_key(&format!("objects/{id}/{index}/{i}"))
                    .await?;
                if !safe_object_key(&key) {
                    return Err(Error::Integrity);
                }
                let digest = hash(&piece);
                let len = piece.len();
                self.put_verified(&placements[i], &key, piece, &digest)
                    .await?;
                shards.push(Shard {
                    index: i,
                    provider: placements[i].clone(),
                    key,
                    sha256: digest,
                    len,
                });
            }
            chunks.push(Chunk {
                index: index as u32,
                plaintext_len: part.len(),
                encoded_len,
                shards,
            });
        }
        catalog.files.push(FileRecord {
            id: id.clone(),
            name,
            size: bytes.len() as u64,
            created_at_ms: now_ms(),
            policy,
            chunks,
            sha256: hash(bytes),
            verified_at_ms: None,
            health: "unknown".into(),
        });
        event(
            &mut catalog,
            "info",
            "upload_readback_complete",
            Some(id.clone()),
        );
        // A lost CAS leaves harmless unreferenced objects; never compensating-delete possibly published data.
        self.commit(catalog, etag).await?;
        Ok(id)
    }
    async fn put_verified(
        &self,
        provider: &str,
        key: &str,
        bytes: Vec<u8>,
        digest: &str,
    ) -> Result<()> {
        let store = self.store(provider)?;
        match store.put(key, bytes, PutCondition::Absent).await {
            Ok(_) | Err(Error::Conflict) => {}
            Err(error) => return Err(error),
        }
        if hash(&store.get(key).await?.bytes) != digest {
            return Err(Error::Integrity);
        }
        Ok(())
    }
    async fn recover(&self, file: &FileRecord) -> Result<(Vec<u8>, usize, usize)> {
        let mut output = Vec::with_capacity(file.size as usize);
        let mut available = 0;
        let mut expected = 0;
        for chunk in &file.chunks {
            let mut pieces = vec![];
            for shard in &chunk.shards {
                expected += 1;
                let bytes = match self.store(&shard.provider) {
                    Ok(store) => store.get(&shard.key).await.ok().map(|o| o.bytes),
                    Err(_) => None,
                }
                .filter(|b| b.len() == shard.len && hash(b) == shard.sha256);
                if bytes.is_some() {
                    available += 1;
                }
                pieces.push(bytes);
            }
            let encoded = decode(pieces, chunk.encoded_len, &file.policy.redundancy)?;
            let plain = if file.policy.confidentiality == Confidentiality::Encrypted {
                open(&self.key, &aad(&file.id, chunk.index as usize), &encoded)?
            } else {
                encoded
            };
            if plain.len() != chunk.plaintext_len {
                return Err(Error::Integrity);
            }
            output.extend_from_slice(&plain);
        }
        if output.len() != file.size as usize || hash(&output) != file.sha256 {
            return Err(Error::Integrity);
        }
        Ok((output, available, expected))
    }
    pub async fn download(&self, file_id: &str) -> Result<Vec<u8>> {
        let catalog = self.snapshot().await?;
        let file = file(&catalog, file_id)?;
        Ok(self.recover(file).await?.0)
    }
    pub async fn verify(&self, file_id: &str) -> Result<Verification> {
        let (mut catalog, etag) = self.load().await?;
        let f = file(&catalog, file_id)?;
        let expected = f.chunks.iter().map(|c| c.shards.len()).sum();
        let (recoverable, available, detail) = match self.recover(f).await {
            Ok((bytes, n, total)) => { drop(Zeroizing::new(bytes)); (true, n, if n == total { "Exact-byte recovery verified now. Independent catalog and key recovery still required." } else { "Recoverable now, but missing or corrupt pieces reduce redundancy. Repair placement before relying on this copy." }.to_string()) },
            Err(_) => (false, 0, "Could not prove exact-byte recovery. Reconnect providers and retain all originals.".into()),
        };
        let checked_at_ms = now_ms();
        let f = catalog
            .files
            .iter_mut()
            .find(|f| f.id == file_id)
            .ok_or(Error::NotFound)?;
        f.verified_at_ms = Some(checked_at_ms);
        f.health = if !recoverable {
            "unrecoverable"
        } else if available < expected {
            "degraded"
        } else {
            "verified"
        }
        .into();
        event(
            &mut catalog,
            if recoverable { "info" } else { "error" },
            if recoverable {
                "recovery_verified"
            } else {
                "recovery_failed"
            },
            Some(file_id.into()),
        );
        self.commit(catalog, etag).await?;
        Ok(Verification {
            file_id: file_id.into(),
            checked_at_ms,
            recoverable,
            available,
            expected,
            detail,
        })
    }
    pub async fn rename(&self, file_id: &str, name: String) -> Result<()> {
        validate_name(&name)?;
        let (mut cat, etag) = self.load().await?;
        cat.files
            .iter_mut()
            .find(|f| f.id == file_id)
            .ok_or(Error::NotFound)?
            .name = name;
        event(&mut cat, "info", "file_renamed", Some(file_id.into()));
        self.commit(cat, etag).await
    }
    pub async fn backup_catalog(&self) -> Result<()> {
        let recovery = self.recovery.as_deref().ok_or_else(|| {
            Error::Invalid("connect an independent catalog recovery provider first".into())
        })?;
        if self.stores[recovery].failure_domain == self.stores[&self.primary].failure_domain {
            return Err(Error::Invalid(
                "catalog recovery copy requires a separate failure domain".into(),
            ));
        }
        let (mut cat, etag) = self.load().await?;
        let store = self.store(recovery)?;
        let condition = match store.get(BACKUP).await {
            Ok(old) => {
                let prior = self.decode_catalog(&old.bytes)?;
                if prior.revision > cat.revision {
                    return Err(Error::Conflict);
                }
                PutCondition::Match(old.etag)
            }
            Err(Error::NotFound) => PutCondition::Absent,
            Err(e) => return Err(e),
        };
        let sealed = seal(
            &self.key,
            CATALOG_AAD,
            &Zeroizing::new(serde_json::to_vec(&cat).map_err(|_| Error::Integrity)?),
        )?;
        let digest = hash(&sealed);
        store.put(BACKUP, sealed, condition).await?;
        if hash(&store.get(BACKUP).await?.bytes) != digest {
            return Err(Error::Integrity);
        }
        cat.recovery_copy_at_ms = Some(now_ms());
        event(&mut cat, "info", "catalog_copy_verified", None);
        self.commit(cat, etag).await
    }
    /// A same-provider checkpoint repairs missing catalog metadata, not provider
    /// loss. Kept separate from backup_catalog's independent-domain safety gate.
    pub async fn checkpoint_catalog(&self) -> Result<()> {
        let (mut cat, etag) = self.load().await?;
        let store = self.store(&self.primary)?;
        let condition = match store.get(BACKUP).await {
            Ok(old) => {
                if self.decode_catalog(&old.bytes)?.revision > cat.revision {
                    return Err(Error::Conflict);
                }
                PutCondition::Match(old.etag)
            }
            Err(Error::NotFound) => PutCondition::Absent,
            Err(error) => return Err(error),
        };
        let encrypted = seal(
            &self.key,
            CATALOG_AAD,
            &Zeroizing::new(serde_json::to_vec(&cat).map_err(|_| Error::Integrity)?),
        )?;
        let digest = hash(&encrypted);
        store.put(BACKUP, encrypted, condition).await?;
        if hash(&store.get(BACKUP).await?.bytes) != digest {
            return Err(Error::Integrity);
        }
        cat.checkpoint_at_ms = Some(now_ms());
        event(&mut cat, "info", "same_provider_checkpoint_verified", None);
        self.commit(cat, etag).await
    }
    pub async fn restore_checkpoint(&self) -> Result<()> {
        self.restore_from(&self.primary).await
    }
    pub async fn restore_catalog(&self) -> Result<()> {
        let recovery = self
            .recovery
            .as_deref()
            .ok_or_else(|| Error::Invalid("no recovery provider configured".into()))?;
        self.restore_from(recovery).await
    }
    async fn restore_from(&self, provider: &str) -> Result<()> {
        let object = self.store(provider)?.get(BACKUP).await?;
        let mut cat = self.decode_catalog(&object.bytes)?;
        // A recovered snapshot may predate placement changes: never replay its retirement instructions.
        for job in &mut cat.jobs {
            if job.state != JobState::Complete {
                job.state = JobState::Failed;
                job.resume_state = None;
                job.last_error =
                    Some("recovered catalog: re-verify files and schedule a new operation".into());
            }
        }
        for f in &mut cat.files {
            f.health = "unknown".into();
            f.verified_at_ms = None;
        }
        event(&mut cat, "warn", "catalog_restored_verify_all_files", None);
        self.save(&cat, PutCondition::Absent).await
    }
    /// Persist a bounded, count-only report in the encrypted authoritative catalog.
    /// Never accepts free-form browser errors or filenames from the caller.
    pub async fn record_diagnostic_report(&self) -> Result<DiagnosticReport> {
        let (mut cat, etag) = self.load().await?;
        let report = DiagnosticReport {
            id: identifier(),
            at_ms: now_ms(),
            revision: cat.revision,
            files: cat.files.len(),
            unavailable: cat
                .files
                .iter()
                .filter(|f| f.health == "unrecoverable")
                .count(),
            degraded: cat.files.iter().filter(|f| f.health == "degraded").count(),
            failed_jobs: cat
                .jobs
                .iter()
                .filter(|j| j.state == JobState::Failed)
                .count(),
            unknown: cat
                .files
                .iter()
                .filter(|f| f.verified_at_ms.is_none())
                .count(),
        };
        cat.reports.push(report.clone());
        if cat.reports.len() > 20 {
            cat.reports.drain(..cat.reports.len() - 20);
        }
        event(
            &mut cat,
            "info",
            "diagnostic_report_saved",
            Some(report.id.clone()),
        );
        self.commit(cat, etag).await?;
        Ok(report)
    }
    pub async fn diagnostics(&self) -> Result<serde_json::Value> {
        let cat = self.snapshot().await?;
        Ok(
            serde_json::json!({"format":1,"generated_at_ms":now_ms(),"revision":cat.revision,
            "files":cat.files.iter().map(|f| serde_json::json!({"id":f.id,"health":f.health,"verified_at_ms":f.verified_at_ms,"pieces":f.chunks.iter().map(|c|c.shards.len()).sum::<usize>()})).collect::<Vec<_>>(),
            "jobs":cat.jobs.iter().map(|j|serde_json::json!({"id":j.id,"state":j.state,"attempts":j.attempts,"due_ms":j.not_before_ms,"updated_at_ms":j.updated_at_ms,"error":j.last_error})).collect::<Vec<_>>(),
            "reports":cat.reports,"events":cat.events,"recovery_copy_at_ms":cat.recovery_copy_at_ms,"checkpoint_at_ms":cat.checkpoint_at_ms,
            "limits":{"executor":"only while a client executor is running","file_bytes":MAX_FILE_BYTES,"source_deletion":"never automatic"}}),
        )
    }

    pub async fn schedule_rotation(
        &self,
        file_id: &str,
        destination: &str,
        not_before_ms: u64,
        retire_source: bool,
    ) -> Result<String> {
        let dest = self
            .stores
            .get(destination)
            .ok_or_else(|| Error::Invalid("destination provider is not connected".into()))?;
        let (mut cat, etag) = self.load().await?;
        if cat.jobs.iter().any(|j| {
            j.file_id == file_id
                && j.state != JobState::Complete
                && !(j.state == JobState::Failed && j.resume_state.is_none())
        }) {
            return Err(Error::Invalid(
                "a rotation already exists for this file; finish or retry it first".into(),
            ));
        }
        let f = file(&cat, file_id)?;
        let providers = f.provider_ids();
        if providers.iter().any(|id| id == destination) {
            return Err(Error::Invalid(
                "destination already holds pieces of this file; choose a spare provider".into(),
            ));
        }
        if f.policy.redundancy == Redundancy::Resilient
            && providers.iter().any(|id| {
                self.stores
                    .get(id)
                    .is_some_and(|s| s.failure_domain == dest.failure_domain)
            })
        {
            return Err(Error::Invalid(
                "destination shares an existing shard failure domain".into(),
            ));
        }
        let source = providers.first().ok_or(Error::Integrity)?.clone();
        let id = identifier();
        let mut moves = vec![];
        for (ci, chunk) in f.chunks.iter().enumerate() {
            for (si, shard) in chunk
                .shards
                .iter()
                .enumerate()
                .filter(|(_, s)| s.provider == source)
            {
                moves.push(ShardMove {
                    chunk: ci,
                    shard: si,
                    old_key: shard.key.clone(),
                    new_key: self
                        .store(destination)?
                        .allocate_key(&format!("objects/{id}/{ci}/{si}"))
                        .await?,
                    sha256: shard.sha256.clone(),
                    len: shard.len,
                });
            }
        }
        if moves.len() != f.chunks.len() {
            return Err(Error::Invalid(
                "file has mixed placement; manual repair required".into(),
            ));
        }
        cat.jobs.push(Job {
            id: id.clone(),
            file_id: file_id.into(),
            source,
            destination: destination.into(),
            state: JobState::Pending,
            not_before_ms,
            updated_at_ms: now_ms(),
            attempts: 0,
            last_error: None,
            retire_source,
            moves,
            resume_state: None,
            next_retry_ms: None,
        });
        event(&mut cat, "info", "rotation_scheduled", Some(id.clone()));
        self.commit(cat, etag).await?;
        Ok(id)
    }
    pub async fn retry_job(&self, job_id: &str) -> Result<()> {
        let (mut cat, etag) = self.load().await?;
        let job = cat
            .jobs
            .iter_mut()
            .find(|j| j.id == job_id)
            .ok_or(Error::NotFound)?;
        if job.state != JobState::Failed {
            return Err(Error::Invalid("only failed jobs can be retried".into()));
        }
        job.state = job
            .resume_state
            .take()
            .ok_or_else(|| Error::Invalid("this recovered job cannot be replayed safely".into()))?;
        job.last_error = None;
        job.next_retry_ms = None;
        job.updated_at_ms = now_ms();
        event(&mut cat, "info", "job_retry_requested", Some(job_id.into()));
        self.commit(cat, etag).await
    }
    pub async fn run_jobs(&self, now: u64) -> Result<usize> {
        for job in self.snapshot().await?.jobs.iter().filter(|j| {
            j.state == JobState::Failed
                && j.resume_state.is_some()
                && j.attempts < 12
                && j.next_retry_ms.is_some_and(|due| due <= now)
                && matches!(
                    j.last_error.as_deref(),
                    Some("unavailable" | "rate_limited")
                )
        }) {
            self.retry_job(&job.id).await?;
        }
        let jobs = self.snapshot().await?.jobs;
        let mut count = 0;
        for job in jobs.into_iter().filter(|j| {
            j.not_before_ms <= now && j.state != JobState::Complete && j.state != JobState::Failed
        }) {
            match self.advance(&job.id).await {
                Ok(()) => count += 1,
                Err(Error::Conflict) => return Err(Error::Conflict),
                Err(error) => {
                    let (mut cat, etag) = self.load().await?;
                    let current = cat
                        .jobs
                        .iter_mut()
                        .find(|j| j.id == job.id)
                        .ok_or(Error::NotFound)?;
                    // A second executor may already have advanced it. Do not clobber its state.
                    if current.state != job.state {
                        continue;
                    }
                    current.resume_state = Some(current.state.clone());
                    current.state = JobState::Failed;
                    current.attempts = current.attempts.saturating_add(1);
                    current.updated_at_ms = now_ms();
                    current.next_retry_ms =
                        Some(now.saturating_add(1_000 * 2u64.pow(current.attempts.min(12))));
                    current.last_error = Some(safe_error(&error).into());
                    event(&mut cat, "error", "job_failed", Some(job.id));
                    self.commit(cat, etag).await?;
                }
            }
        }
        Ok(count)
    }
    async fn advance(&self, job_id: &str) -> Result<()> {
        let initial = self.snapshot().await?;
        let initial_job = initial
            .jobs
            .iter()
            .find(|j| j.id == job_id)
            .ok_or(Error::NotFound)?;
        if initial_job.state == JobState::Published && initial_job.retire_source {
            // The independent recovery catalog must point at the replacement before old bytes disappear.
            self.backup_catalog().await?;
        }
        let (mut cat, etag) = self.load().await?;
        let index = cat
            .jobs
            .iter()
            .position(|j| j.id == job_id)
            .ok_or(Error::NotFound)?;
        let job = cat.jobs[index].clone();
        // A concurrent executor may have advanced after the initial read. In particular,
        // never enter Published retirement without the independent backup above.
        if job.state != initial_job.state {
            return Err(Error::Conflict);
        }
        if matches!(job.state, JobState::Complete | JobState::Failed) {
            return Ok(());
        }
        let f = file(&cat, &job.file_id)?;
        for m in &job.moves {
            let shard = f
                .chunks
                .get(m.chunk)
                .and_then(|c| c.shards.get(m.shard))
                .ok_or(Error::Integrity)?;
            let published = job.state == JobState::Published;
            if shard.key != (if published { &m.new_key } else { &m.old_key }).as_str()
                || shard.provider
                    != (if published {
                        &job.destination
                    } else {
                        &job.source
                    })
                    .as_str()
            {
                return Err(Error::Conflict);
            }
        }
        let next = match job.state {
            JobState::Pending => {
                for m in &job.moves {
                    let bytes = self.store(&job.source)?.get(&m.old_key).await?.bytes;
                    if bytes.len() != m.len || hash(&bytes) != m.sha256 {
                        return Err(Error::Integrity);
                    }
                    self.put_verified(&job.destination, &m.new_key, bytes, &m.sha256)
                        .await?;
                }
                JobState::Copied
            }
            JobState::Copied => {
                self.verify_moves(&job).await?;
                JobState::Verified
            }
            JobState::Verified => {
                self.verify_moves(&job).await?;
                let f = cat
                    .files
                    .iter_mut()
                    .find(|f| f.id == job.file_id)
                    .ok_or(Error::NotFound)?;
                for m in &job.moves {
                    let shard = &mut f.chunks[m.chunk].shards[m.shard];
                    shard.key = m.new_key.clone();
                    shard.provider = job.destination.clone();
                }
                f.verified_at_ms = None;
                f.health = "unknown".into();
                // Placement intent follows the verified migration, not stale upload destinations.
                f.policy.placement = f.provider_ids();
                JobState::Published
            }
            JobState::Published => {
                self.verify_moves(&job).await?;
                if job.retire_source {
                    // Verify the complete current file, not just a provider ping, before any retirement.
                    let (recovered, available, expected) = self.recover(f).await?;
                    drop(Zeroizing::new(recovered));
                    if available != expected {
                        return Err(Error::Integrity);
                    }
                    for m in &job.moves {
                        if cat
                            .files
                            .iter()
                            .flat_map(|f| &f.chunks)
                            .flat_map(|c| &c.shards)
                            .any(|s| s.provider == job.source && s.key == m.old_key)
                        {
                            return Err(Error::Conflict);
                        }
                        match self.store(&job.source)?.delete(&m.old_key).await {
                            Ok(()) | Err(Error::NotFound) => {}
                            Err(error) => return Err(error),
                        }
                    }
                }
                JobState::Complete
            }
            _ => return Ok(()),
        };
        cat.jobs[index].state = next;
        cat.jobs[index].updated_at_ms = now_ms();
        cat.jobs[index].attempts = cat.jobs[index].attempts.saturating_add(1);
        cat.jobs[index].next_retry_ms = None;
        event(&mut cat, "info", "job_transition", Some(job.id));
        self.commit(cat, etag).await
    }
    async fn verify_moves(&self, job: &Job) -> Result<()> {
        for m in &job.moves {
            let bytes = self.store(&job.destination)?.get(&m.new_key).await?.bytes;
            if bytes.len() != m.len || hash(&bytes) != m.sha256 {
                return Err(Error::Integrity);
            }
        }
        Ok(())
    }
}
fn file<'a>(cat: &'a Catalog, id: &str) -> Result<&'a FileRecord> {
    cat.files.iter().find(|f| f.id == id).ok_or(Error::NotFound)
}
fn aad(id: &str, chunk: usize) -> Vec<u8> {
    format!("kplr:file:v1:{id}:{chunk}").into_bytes()
}
fn validate_name(name: &str) -> Result<()> {
    if name.is_empty()
        || name.len() > 255
        || name
            .chars()
            .any(|c| c.is_control() || c == '/' || c == '\\')
        || name == "."
        || name == ".."
    {
        return Err(Error::Invalid(
            "use a filename of 1–255 bytes without separators or control characters".into(),
        ));
    }
    Ok(())
}
fn event(cat: &mut Catalog, level: &str, code: &str, subject: Option<String>) {
    cat.events.push(Event {
        at_ms: now_ms(),
        level: level.into(),
        code: code.into(),
        subject,
    });
    if cat.events.len() > 200 {
        cat.events.drain(..cat.events.len() - 200);
    }
}
fn safe_error(error: &Error) -> &'static str {
    match error {
        Error::Unauthorized => "authorization",
        Error::Quota => "quota",
        Error::RateLimited => "rate_limited",
        Error::Unavailable => "unavailable",
        Error::NotFound => "missing_object",
        Error::Integrity => "integrity",
        Error::Conflict => "conflict",
        Error::Invalid(_) => "invalid_operation",
    }
}
fn encode(bytes: &[u8], redundancy: &Redundancy) -> Result<Vec<Vec<u8>>> {
    if *redundancy == Redundancy::Single {
        return Ok(vec![bytes.to_vec()]);
    }
    let size = bytes.len().div_ceil(2).max(1);
    let mut shards = vec![vec![0; size]; 3];
    for (i, byte) in bytes.iter().enumerate() {
        shards[i / size][i % size] = *byte;
    }
    ReedSolomon::new(2, 1)
        .map_err(|_| Error::Integrity)?
        .encode(&mut shards)
        .map_err(|_| Error::Integrity)?;
    Ok(shards)
}
fn decode(
    mut pieces: Vec<Option<Vec<u8>>>,
    len: usize,
    redundancy: &Redundancy,
) -> Result<Vec<u8>> {
    if *redundancy == Redundancy::Single {
        return pieces.pop().flatten().ok_or(Error::Integrity);
    }
    ReedSolomon::new(2, 1)
        .map_err(|_| Error::Integrity)?
        .reconstruct(&mut pieces)
        .map_err(|_| Error::Integrity)?;
    let mut bytes = Vec::with_capacity(len);
    for piece in pieces.into_iter().take(2) {
        bytes.extend_from_slice(&piece.ok_or(Error::Integrity)?);
    }
    if bytes.len() < len {
        return Err(Error::Integrity);
    }
    bytes.truncate(len);
    Ok(bytes)
}
fn safe_object_key(key: &str) -> bool {
    key.starts_with("objects/") && key.len() < 200 && key.split('/').all(valid_id)
}
fn validate_catalog(cat: &Catalog) -> Result<()> {
    if cat.version != 1
        || cat.files.len() > 10000
        || cat.jobs.len() > 10000
        || cat.events.len() > 200
        || cat.reports.len() > 20
    {
        return Err(Error::Integrity);
    }
    if cat.reports.iter().any(|r| {
        !valid_id(&r.id)
            || r.files > 10000
            || r.unavailable > r.files
            || r.degraded > r.files
            || r.unknown > r.files
            || r.failed_jobs > 10000
    }) {
        return Err(Error::Integrity);
    }
    let mut ids = BTreeSet::new();
    for f in &cat.files {
        if !valid_id(&f.id)
            || !ids.insert(&f.id)
            || validate_name(&f.name).is_err()
            || f.size > MAX_FILE_BYTES as u64
            || f.chunks.len() != (f.size as usize).div_ceil(CHUNK_BYTES).max(1)
        {
            return Err(Error::Integrity);
        }
        let n = if f.policy.redundancy == Redundancy::Single {
            1
        } else {
            3
        };
        let mut len = 0;
        for (i, c) in f.chunks.iter().enumerate() {
            if c.index as usize != i
                || c.plaintext_len > CHUNK_BYTES
                || c.encoded_len
                    != c.plaintext_len
                        + if f.policy.confidentiality == Confidentiality::Encrypted {
                            33
                        } else {
                            0
                        }
                || c.shards.len() != n
            {
                return Err(Error::Integrity);
            }
            let expected_len = if n == 1 {
                c.encoded_len
            } else {
                c.encoded_len.div_ceil(2).max(1)
            };
            let mut providers = BTreeSet::new();
            for (si, s) in c.shards.iter().enumerate() {
                if s.index != si
                    || !valid_id(&s.provider)
                    || !providers.insert(&s.provider)
                    || !safe_object_key(&s.key)
                    || s.len != expected_len
                    || s.sha256.len() != 64
                {
                    return Err(Error::Integrity);
                }
            }
            len += c.plaintext_len;
        }
        if len as u64 != f.size || f.sha256.len() != 64 {
            return Err(Error::Integrity);
        }
    }
    let mut jobs = BTreeSet::new();
    for j in &cat.jobs {
        if !valid_id(&j.id)
            || !jobs.insert(&j.id)
            || !valid_id(&j.source)
            || !valid_id(&j.destination)
            || j.source == j.destination
            || !ids.contains(&j.file_id)
            || j.moves.is_empty()
            || j.moves.len() > 32
        {
            return Err(Error::Integrity);
        }
        if j.moves.iter().any(|m| {
            !safe_object_key(&m.old_key)
                || !safe_object_key(&m.new_key)
                || m.old_key == m.new_key
                || m.len > CHUNK_BYTES + 33
                || m.chunk >= 32
                || m.shard > 2
        }) {
            return Err(Error::Integrity);
        }
    }
    Ok(())
}
