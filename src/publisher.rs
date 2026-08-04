use crate::config::AppConfig;
use crate::ndn_server;
use crate::schema::{
    DriverMetadataDocument, INDEX_FORMAT, Index, IndexManifest, MANIFEST_FORMAT, Manifest,
    ManifestFile, Tombstone, Track, validate_driver_name, validate_metadata,
};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

const MAX_PROVIDER_BYTES: u64 = 64 * 1024 * 1024;
const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;
const MAX_MANIFEST_METADATA_BYTES: u64 = 512 * 1024 * 1024;
const MAX_PROVIDERS: usize = 1024;
const MIN_NDN_LOCAL_LINK_BYTES: usize = 12 * 1024;

#[derive(Clone)]
pub struct InboxDocument {
    pub document: DriverMetadataDocument,
}

#[derive(Debug, Serialize)]
pub struct PublishResult {
    pub outcome: String,
    pub revision_seq: u64,
    pub added: Vec<String>,
    pub changed: Vec<String>,
    pub removed: Vec<String>,
    pub source_url: String,
}

#[derive(Debug, Serialize)]
pub struct Status {
    pub initialized: bool,
    pub source_url: String,
    pub index_revision_seq: u64,
    pub manifest_revision_seq: u64,
    pub providers: Vec<StatusProvider>,
    pub tombstones: Vec<Tombstone>,
}

#[derive(Debug, Serialize)]
pub struct StatusProvider {
    pub provider_driver: String,
    pub revision_seq: u64,
    pub obj_id: String,
    pub path: String,
}

#[derive(Debug, Deserialize)]
struct Sidecar {
    obj_id: String,
    path_obj_jwt: Option<String>,
    #[serde(flatten)]
    other: BTreeMap<String, serde_json::Value>,
}

pub fn load_inbox(config: &AppConfig) -> Result<BTreeMap<String, InboxDocument>> {
    config.create_layout()?;
    let mut documents = BTreeMap::new();
    for entry in std::fs::read_dir(&config.inbox_dir)? {
        let entry = entry?;
        let path = entry.path();
        if !entry.file_type()?.is_file() {
            continue;
        }
        if path.extension().and_then(|value| value.to_str()) != Some("json") {
            continue;
        }
        let size = entry.metadata()?.len();
        if size > MAX_PROVIDER_BYTES {
            bail!("inbox file exceeds 64 MiB: {}", path.display());
        }
        let stem = path
            .file_stem()
            .and_then(|value| value.to_str())
            .ok_or_else(|| anyhow::anyhow!("invalid inbox filename: {}", path.display()))?;
        validate_driver_name(stem)?;
        let bytes = std::fs::read(&path)?;
        let document: DriverMetadataDocument = serde_json::from_slice(&bytes)
            .with_context(|| format!("parse provider metadata {}", path.display()))?;
        validate_metadata(&document)
            .with_context(|| format!("validate provider metadata {}", path.display()))?;
        if document.provider_driver != stem {
            bail!(
                "{} provider_driver '{}' does not match filename '{}'",
                path.display(),
                document.provider_driver,
                stem
            );
        }
        documents.insert(stem.to_string(), InboxDocument { document });
    }
    if documents.len() > MAX_PROVIDERS {
        bail!("inbox contains more than {MAX_PROVIDERS} provider files");
    }
    if documents.is_empty() {
        bail!("inbox contains no provider metadata JSON files");
    }
    Ok(documents)
}

pub async fn publish(
    config: &AppConfig,
    allow_delete: bool,
    dry_run: bool,
) -> Result<PublishResult> {
    config.validate_runtime()?;
    let _lock = PublishLock::acquire(&config.state_dir)?;
    let inbox = load_inbox(config)?;
    let current = load_current(config)?;
    let current_files = current
        .as_ref()
        .map(|value| {
            value
                .manifest
                .files
                .iter()
                .map(|file| (file.provider_driver.clone(), file.clone()))
                .collect::<BTreeMap<_, _>>()
        })
        .unwrap_or_default();
    let current_tombstones = current
        .as_ref()
        .map(|value| {
            value
                .manifest
                .tombstones
                .iter()
                .map(|item| (item.provider_driver.clone(), item.revision_seq))
                .collect::<BTreeMap<_, _>>()
        })
        .unwrap_or_default();

    let desired = inbox.keys().cloned().collect::<BTreeSet<_>>();
    let existing = current_files.keys().cloned().collect::<BTreeSet<_>>();
    let removed = existing.difference(&desired).cloned().collect::<Vec<_>>();
    if !removed.is_empty() && !allow_delete {
        bail!(
            "publishing would remove providers: {}; inspect the inbox and pass --allow-delete to confirm",
            removed.join(", ")
        );
    }

    let mut added = Vec::new();
    let mut changed = Vec::new();
    let mut planned_documents = BTreeMap::new();
    for (driver, input) in &inbox {
        let previous = current_files.get(driver);
        let comparison_revision = previous.map(|file| file.revision_seq).unwrap_or(1);
        let mut comparison = input.document.clone();
        comparison.revision_seq = comparison_revision;
        let unchanged = previous
            .filter(|file| file.schema_version == comparison.schema_version)
            .map(|file| load_published_document(config, file))
            .transpose()?
            .is_some_and(|published| documents_equal(&comparison, &published));
        let revision = if unchanged {
            comparison_revision
        } else if let Some(previous) = previous {
            changed.push(driver.clone());
            previous
                .revision_seq
                .checked_add(1)
                .ok_or_else(|| anyhow::anyhow!("provider revision overflow for {driver}"))?
        } else {
            added.push(driver.clone());
            current_tombstones
                .get(driver)
                .copied()
                .unwrap_or(0)
                .checked_add(1)
                .ok_or_else(|| anyhow::anyhow!("provider revision overflow for {driver}"))?
        };
        let mut document = input.document.clone();
        document.revision_seq = revision;
        planned_documents.insert(driver.clone(), (document, unchanged));
    }

    if added.is_empty() && changed.is_empty() && removed.is_empty() {
        let revision = current
            .as_ref()
            .map(|value| value.manifest.revision_seq)
            .unwrap_or(0);
        return Ok(PublishResult {
            outcome: "unchanged".to_string(),
            revision_seq: revision,
            added,
            changed,
            removed,
            source_url: config.source_url(),
        });
    }

    validate_metadata_budget(&planned_documents)?;

    let next_revision = current
        .as_ref()
        .map(|value| value.index.index_revision_seq)
        .unwrap_or(0)
        .checked_add(1)
        .ok_or_else(|| anyhow::anyhow!("index revision overflow"))?;

    if dry_run {
        return Ok(PublishResult {
            outcome: "dry_run".to_string(),
            revision_seq: next_revision,
            added,
            changed,
            removed,
            source_url: config.source_url(),
        });
    }

    let providers_dir = config.publish_dir.join("aicc/driver-metadata/v1/providers");
    std::fs::create_dir_all(&providers_dir)?;
    let mut files = Vec::new();
    for (driver, (document, unchanged)) in &planned_documents {
        if *unchanged {
            files.push(current_files[driver].clone());
            continue;
        }
        let filename = format!("{}-{}.json", driver, document.revision_seq);
        let path = providers_dir.join(&filename);
        write_immutable_json(&path, document)?;
    }

    ndn_server::objectify(config).await?;

    for (driver, (document, unchanged)) in &planned_documents {
        if *unchanged {
            continue;
        }
        let filename = format!("{}-{}.json", driver, document.revision_seq);
        let path = providers_dir.join(&filename);
        let obj_id = read_sidecar_obj_id(&path)?;
        files.push(ManifestFile {
            provider_driver: driver.clone(),
            path: format!("v1/providers/{filename}"),
            schema_version: document.schema_version,
            revision_seq: document.revision_seq,
            obj_id,
        });
    }
    files.sort_by(|left, right| left.provider_driver.cmp(&right.provider_driver));

    let mut tombstones = current_tombstones;
    for driver in &removed {
        let previous = current_files[driver].revision_seq;
        let revision = previous
            .max(tombstones.get(driver).copied().unwrap_or(0))
            .checked_add(1)
            .ok_or_else(|| anyhow::anyhow!("tombstone revision overflow for {driver}"))?;
        tombstones.insert(driver.clone(), revision);
    }
    for driver in inbox.keys() {
        tombstones.remove(driver);
    }
    let manifest = Manifest {
        format: MANIFEST_FORMAT.to_string(),
        protocol_version: 1,
        protocol_revision: 0,
        revision_seq: next_revision,
        required_features: Vec::new(),
        files,
        tombstones: tombstones
            .into_iter()
            .map(|(provider_driver, revision_seq)| Tombstone {
                provider_driver,
                revision_seq,
            })
            .collect(),
    };
    let manifest_name = format!("manifest-{next_revision}.json");
    let manifest_path = config
        .publish_dir
        .join("aicc/driver-metadata/v1")
        .join(&manifest_name);
    if pretty_json(&manifest)?.len() as u64 > MAX_MANIFEST_BYTES {
        bail!("metadata manifest exceeds 1 MiB");
    }
    write_immutable_json(&manifest_path, &manifest)?;
    ndn_server::objectify(config).await?;
    let manifest_obj_id = read_sidecar_obj_id(&manifest_path)?;

    let index = Index {
        format: INDEX_FORMAT.to_string(),
        index_version: 1,
        index_revision: 0,
        index_revision_seq: next_revision,
        required_features: Vec::new(),
        tracks: vec![Track {
            protocol_version: 1,
            protocol_revision: 0,
            revision_seq: next_revision,
            required_features: Vec::new(),
            manifest: IndexManifest {
                path: format!("v1/{manifest_name}"),
                obj_id: manifest_obj_id,
            },
        }],
    };
    let index_path = config.publish_dir.join("aicc/driver-metadata/index.json");
    write_replaceable_json(&index_path, &index)?;
    ndn_server::objectify(config).await?;
    let _ = read_sidecar_obj_id(&index_path)?;

    Ok(PublishResult {
        outcome: "published".to_string(),
        revision_seq: next_revision,
        added,
        changed,
        removed,
        source_url: config.source_url(),
    })
}

pub fn status(config: &AppConfig) -> Result<Status> {
    let current = load_current(config)?;
    let Some(current) = current else {
        return Ok(Status {
            initialized: false,
            source_url: config.source_url(),
            index_revision_seq: 0,
            manifest_revision_seq: 0,
            providers: Vec::new(),
            tombstones: Vec::new(),
        });
    };
    Ok(Status {
        initialized: true,
        source_url: config.source_url(),
        index_revision_seq: current.index.index_revision_seq,
        manifest_revision_seq: current.manifest.revision_seq,
        providers: current
            .manifest
            .files
            .into_iter()
            .map(|file| StatusProvider {
                provider_driver: file.provider_driver,
                revision_seq: file.revision_seq,
                obj_id: file.obj_id,
                path: file.path,
            })
            .collect(),
        tombstones: current.manifest.tombstones,
    })
}

struct CurrentPublication {
    index: Index,
    manifest: Manifest,
}

fn load_current(config: &AppConfig) -> Result<Option<CurrentPublication>> {
    let index_path = config.publish_dir.join("aicc/driver-metadata/index.json");
    if !index_path.exists() {
        return Ok(None);
    }
    let index: Index =
        serde_json::from_slice(&std::fs::read(&index_path)?).context("parse current index")?;
    if index.format != INDEX_FORMAT
        || index.index_version != 1
        || !index.required_features.is_empty()
        || index.tracks.len() != 1
    {
        bail!("current index is incompatible or damaged");
    }
    let track = &index.tracks[0];
    if track.protocol_version != 1 || track.revision_seq != index.index_revision_seq {
        bail!("current index track is inconsistent");
    }
    let manifest_path = safe_public_path(config, &track.manifest.path)?;
    let manifest: Manifest = serde_json::from_slice(&std::fs::read(&manifest_path)?)
        .context("parse current manifest")?;
    if manifest.format != MANIFEST_FORMAT
        || manifest.protocol_version != 1
        || manifest.revision_seq != track.revision_seq
        || !manifest.required_features.is_empty()
    {
        bail!("current manifest is incompatible or damaged");
    }
    let sidecar_id = read_sidecar_obj_id(&manifest_path)?;
    if sidecar_id != track.manifest.obj_id {
        bail!("current manifest ObjectId does not match index");
    }
    Ok(Some(CurrentPublication { index, manifest }))
}

fn load_published_document(
    config: &AppConfig,
    file: &ManifestFile,
) -> Result<DriverMetadataDocument> {
    let path = safe_public_path(config, &file.path)?;
    let document: DriverMetadataDocument = serde_json::from_slice(&std::fs::read(&path)?)?;
    validate_metadata(&document)?;
    if document.provider_driver != file.provider_driver
        || document.schema_version != file.schema_version
        || document.revision_seq != file.revision_seq
        || read_sidecar_obj_id(&path)? != file.obj_id
    {
        bail!(
            "published provider metadata is inconsistent: {}",
            file.provider_driver
        );
    }
    Ok(document)
}

fn safe_public_path(config: &AppConfig, relative: &str) -> Result<PathBuf> {
    if relative.starts_with('/') || relative.contains("..") || relative.contains('\\') {
        bail!("unsafe publication path: {relative}");
    }
    let base = config.publish_dir.join("aicc/driver-metadata");
    Ok(base.join(relative))
}

fn documents_equal(left: &DriverMetadataDocument, right: &DriverMetadataDocument) -> bool {
    serde_json::to_value(left).ok() == serde_json::to_value(right).ok()
}

fn validate_metadata_budget(
    documents: &BTreeMap<String, (DriverMetadataDocument, bool)>,
) -> Result<()> {
    let mut total = 0u64;
    for (driver, (document, _)) in documents {
        let size = pretty_json(document)?.len() as u64;
        if size > MAX_PROVIDER_BYTES {
            bail!("provider metadata exceeds 64 MiB after serialization: {driver}");
        }
        total = total
            .checked_add(size)
            .ok_or_else(|| anyhow::anyhow!("provider metadata total size overflow"))?;
        if total > MAX_MANIFEST_METADATA_BYTES {
            bail!("manifest provider metadata exceeds 512 MiB in total");
        }
    }
    Ok(())
}

fn write_immutable_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let bytes = pretty_json(value)?;
    if path.exists() {
        if std::fs::read(path)? == bytes {
            return Ok(());
        }
        bail!("immutable publication conflict at {}", path.display());
    }
    write_temp(path, &bytes, false)
}

fn write_replaceable_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    write_temp(path, &pretty_json(value)?, true)
}

fn pretty_json<T: Serialize>(value: &T) -> Result<Vec<u8>> {
    let mut bytes = serde_json::to_vec_pretty(value)?;
    bytes.push(b'\n');
    bytes.resize(bytes.len().max(MIN_NDN_LOCAL_LINK_BYTES), b' ');
    Ok(bytes)
}

fn write_temp(path: &Path, bytes: &[u8], replace: bool) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("publication path has no parent"))?;
    std::fs::create_dir_all(parent)?;
    let temp = parent.join(format!(
        ".{}.{}.part",
        path.file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("publish"),
        std::process::id()
    ));
    let mut file = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(&temp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    if replace {
        atomic_replace(&temp, path)?;
    } else {
        match std::fs::rename(&temp, path) {
            Ok(()) => {}
            Err(_err) if path.exists() && std::fs::read(path)? == bytes => {
                let _ = std::fs::remove_file(&temp);
            }
            Err(err) => return Err(err.into()),
        }
    }
    sync_parent(parent)?;
    Ok(())
}

fn read_sidecar_obj_id(path: &Path) -> Result<String> {
    let sidecar_path = PathBuf::from(format!("{}.cyobj", path.display()));
    let sidecar: Sidecar = serde_json::from_slice(
        &std::fs::read(&sidecar_path)
            .with_context(|| format!("read NDN sidecar {}", sidecar_path.display()))?,
    )?;
    if sidecar.obj_id.is_empty()
        || sidecar
            .path_obj_jwt
            .as_deref()
            .unwrap_or_default()
            .is_empty()
    {
        bail!(
            "NDN sidecar is unsigned or invalid: {}",
            sidecar_path.display()
        );
    }
    let _ = sidecar.other;
    Ok(sidecar.obj_id)
}

struct PublishLock {
    path: PathBuf,
}

impl PublishLock {
    fn acquire(state_dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(state_dir)?;
        let path = state_dir.join("publish.lock");
        let mut file = match open_publish_lock(&path) {
            Ok(file) => file,
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists && stale_lock(&path) => {
                std::fs::remove_file(&path)?;
                open_publish_lock(&path)?
            }
            Err(err) => {
                return Err(err).with_context(|| {
                    format!(
                        "acquire publish lock {}; another publish may be running",
                        path.display()
                    )
                });
            }
        };
        writeln!(file, "{}", std::process::id())?;
        file.sync_all()?;
        Ok(Self { path })
    }
}

fn open_publish_lock(path: &Path) -> std::io::Result<std::fs::File> {
    OpenOptions::new().create_new(true).write(true).open(path)
}

#[cfg(target_os = "linux")]
fn stale_lock(path: &Path) -> bool {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|value| value.trim().parse::<u32>().ok())
        .is_some_and(|pid| !Path::new("/proc").join(pid.to_string()).exists())
}

#[cfg(not(target_os = "linux"))]
fn stale_lock(_path: &Path) -> bool {
    false
}

impl Drop for PublishLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(unix)]
fn sync_parent(path: &Path) -> Result<()> {
    std::fs::File::open(path)?.sync_all()?;
    Ok(())
}

#[cfg(not(unix))]
fn sync_parent(_path: &Path) -> Result<()> {
    Ok(())
}

#[cfg(not(windows))]
pub fn atomic_replace(source: &Path, destination: &Path) -> Result<()> {
    std::fs::rename(source, destination)?;
    Ok(())
}

#[cfg(windows)]
pub fn atomic_replace(source: &Path, destination: &Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    const MOVEFILE_REPLACE_EXISTING: u32 = 0x0000_0001;
    const MOVEFILE_WRITE_THROUGH: u32 = 0x0000_0008;
    #[link(name = "Kernel32")]
    unsafe extern "system" {
        fn MoveFileExW(existing: *const u16, new: *const u16, flags: u32) -> i32;
    }
    fn wide(path: &Path) -> Result<Vec<u16>> {
        let mut value = path.as_os_str().encode_wide().collect::<Vec<_>>();
        if value.contains(&0) {
            bail!("path contains an embedded null");
        }
        value.push(0);
        Ok(value)
    }
    let source = wide(source)?;
    let destination = wide(destination)?;
    let result = unsafe {
        MoveFileExW(
            source.as_ptr(),
            destination.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if result == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::METADATA_FORMAT;
    use tempfile::tempdir;

    const TEST_PRIVATE_KEY: &str = "-----BEGIN PRIVATE KEY-----\nMC4CAQAwBQYDK2VwBCIEIJBRONAzbwpIOwm0ugIQNyZJrDXxZF7HoPWAZesMedOr\n-----END PRIVATE KEY-----\n";

    #[test]
    fn inbox_rejects_filename_identity_mismatch() {
        let temp = tempdir().unwrap();
        let config = test_config(temp.path());
        config.create_layout().unwrap();
        let document = minimal_document("openai");
        std::fs::write(
            config.inbox_dir.join("claude.json"),
            serde_json::to_vec(&document).unwrap(),
        )
        .unwrap();
        assert!(load_inbox(&config).is_err());
    }

    #[test]
    fn inbox_accepts_valid_complete_set() {
        let temp = tempdir().unwrap();
        let config = test_config(temp.path());
        config.create_layout().unwrap();
        let document = minimal_document("openai");
        std::fs::write(
            config.inbox_dir.join("openai.json"),
            serde_json::to_vec(&document).unwrap(),
        )
        .unwrap();
        let loaded = load_inbox(&config).unwrap();
        assert_eq!(loaded.len(), 1);
    }

    #[test]
    fn current_openai_example_is_valid() {
        let document: DriverMetadataDocument =
            serde_json::from_str(include_str!("../examples/inbox/openai.json")).unwrap();
        validate_metadata(&document).unwrap();
    }

    #[tokio::test]
    async fn publish_versions_changes_and_requires_delete_confirmation() {
        let _ = env_logger::Builder::from_env(env_logger::Env::default())
            .is_test(true)
            .try_init();
        let temp = tempdir().unwrap();
        let config = test_config(temp.path());
        config.create_layout().unwrap();
        config.write_store_layout().unwrap();
        std::fs::write(&config.signing_key_path, TEST_PRIVATE_KEY).unwrap();

        let input_path = config.inbox_dir.join("openai.json");
        let mut document = minimal_document("openai");
        std::fs::write(&input_path, serde_json::to_vec(&document).unwrap()).unwrap();

        let first = publish(&config, false, false).await.unwrap();
        assert_eq!(first.outcome, "published");
        assert_eq!(first.revision_seq, 1);
        assert_eq!(first.added, vec!["openai"]);
        let publication = load_current(&config).unwrap().unwrap();
        assert_eq!(publication.manifest.protocol_version, 1);
        assert_eq!(publication.manifest.files[0].schema_version, 2);
        assert_eq!(
            publication.manifest.files[0].path,
            "v1/providers/openai-1.json"
        );
        assert!(
            config
                .publish_dir
                .join("aicc/driver-metadata/index.json.cyobj")
                .is_file()
        );

        let unchanged = publish(&config, false, false).await.unwrap();
        assert_eq!(unchanged.outcome, "unchanged");
        assert_eq!(unchanged.revision_seq, 1);

        document.defaults.model_driver = Some("openai-compatible".to_string());
        std::fs::write(&input_path, serde_json::to_vec(&document).unwrap()).unwrap();
        let changed = publish(&config, false, false).await.unwrap();
        assert_eq!(changed.revision_seq, 2);
        assert_eq!(changed.changed, vec!["openai"]);

        std::fs::remove_file(&input_path).unwrap();
        let claude = minimal_document("claude");
        std::fs::write(
            config.inbox_dir.join("claude.json"),
            serde_json::to_vec(&claude).unwrap(),
        )
        .unwrap();
        assert!(publish(&config, false, false).await.is_err());

        let removed = publish(&config, true, false).await.unwrap();
        assert_eq!(removed.revision_seq, 3);
        assert_eq!(removed.added, vec!["claude"]);
        assert_eq!(removed.removed, vec!["openai"]);
        let status = status(&config).unwrap();
        assert_eq!(status.providers.len(), 1);
        assert_eq!(status.providers[0].provider_driver, "claude");
        assert_eq!(status.tombstones[0].provider_driver, "openai");
        assert_eq!(status.tombstones[0].revision_seq, 3);
    }

    fn minimal_document(driver: &str) -> DriverMetadataDocument {
        DriverMetadataDocument {
            format: METADATA_FORMAT.to_string(),
            schema_version: 2,
            provider_driver: driver.to_string(),
            ..Default::default()
        }
    }

    fn test_config(root: &Path) -> AppConfig {
        AppConfig {
            host: "metadata.example.com".to_string(),
            inbox_dir: root.join("inbox"),
            publish_dir: root.join("public"),
            state_dir: root.join("state"),
            store_layout_path: root.join("store_layout.json"),
            store_dir: root.join("store"),
            signing_key_path: root.join("key.pem"),
            signing_kid: "#publish".to_string(),
        }
    }
}
