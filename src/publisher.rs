use crate::{config::AppConfig, ndn_server};
use anyhow::{Context, Result, bail};
use config_feed::publish::{build_folder, check_lock, sign_folder};
use config_feed::{FeedItem, ItemKey, SnapshotClaims, decode_snapshot_unverified, system_clock};
use jsonwebtoken::EncodingKey;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Debug, Serialize)]
pub struct ItemSummary {
    pub kind: String,
    pub id: String,
    pub schema_version: u32,
    pub iat: u64,
    pub obj_id: String,
}

#[derive(Debug, Serialize)]
pub struct LockResult {
    pub added: Vec<String>,
    pub changed: Vec<String>,
    pub removed: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct PublishResult {
    pub outcome: String,
    pub snapshot_iat: Option<u64>,
    pub snapshot_exp: Option<u64>,
    pub added: Vec<String>,
    pub changed: Vec<String>,
    pub removed: Vec<String>,
    pub source_url: String,
    pub snapshot_url: String,
    pub items: usize,
}

#[derive(Debug, Serialize)]
pub struct Status {
    pub initialized: bool,
    pub source_url: String,
    pub snapshot_url: String,
    pub publisher: Option<String>,
    pub namespace: Option<String>,
    pub channel: Option<String>,
    pub snapshot_iat: Option<u64>,
    pub snapshot_exp: Option<u64>,
    pub expired: bool,
    pub items: Vec<ItemSummary>,
}

pub fn validate(config: &AppConfig) -> Result<Vec<ItemSummary>> {
    config.create_layout()?;
    check_lock(&config.inbox_dir).map_err(|problems| anyhow::anyhow!(problems.join("\n")))?;
    let (layout, items) = config_feed::publish::items_from_dir(&config.inbox_dir)
        .map_err(|error| anyhow::anyhow!(error.to_string()))?;
    if layout.namespace != "aicc" {
        bail!("feed namespace must be `aicc`, got `{}`", layout.namespace);
    }
    if items.is_empty() {
        bail!("AICC feed contains no metadata items");
    }
    Ok(items.iter().map(item_summary).collect())
}

pub fn update_lock(config: &AppConfig) -> Result<LockResult> {
    config.create_layout()?;
    let changes = config_feed::publish::update_lock(&config.inbox_dir, now())
        .map_err(|error| anyhow::anyhow!(error.to_string()))?;
    Ok(LockResult {
        added: keys(&changes.added),
        changed: keys(&changes.changed),
        removed: keys(&changes.removed),
    })
}

pub async fn publish(
    config: &AppConfig,
    allow_delete: bool,
    dry_run: bool,
) -> Result<PublishResult> {
    config.validate_runtime()?;
    let _lock = PublishLock::acquire(&config.state_dir)?;
    let desired = validate(config)?;
    let current = load_current(config)?;
    let (added, changed, removed) = diff(&desired, current.as_ref());
    if !removed.is_empty() && !allow_delete {
        bail!(
            "publishing would remove items: {}; pass --allow-delete to confirm",
            removed.join(", ")
        );
    }
    if dry_run {
        return Ok(result(
            "dry_run",
            current.as_ref().map(|v| v.iat),
            current.as_ref().map(|v| v.exp),
            (added, changed, removed),
            config,
            desired.len(),
        ));
    }
    let build = build_folder(&config.inbox_dir, &config.channel, &config.publish_dir)
        .map_err(|error| anyhow::anyhow!(error.to_string()))?;
    if build.namespace != "aicc" {
        bail!("refusing to publish namespace `{}`", build.namespace);
    }
    let key_bytes = std::fs::read(&config.signing_key_path)
        .with_context(|| format!("read signing key {}", config.signing_key_path.display()))?;
    let key = EncodingKey::from_ed_pem(&key_bytes)
        .context("signing key is not an Ed25519 PEM private key")?;
    let signed = sign_folder(
        &config.publish_dir,
        "aicc",
        &config.channel,
        &key,
        &config.signing_kid,
        &config.publisher,
        config.snapshot_exp_days,
        now(),
    )
    .map_err(|error| anyhow::anyhow!(error.to_string()))?;
    pad_for_local_link(&signed.snapshot)?;
    // cyfs-dir sidecars are transport artifacts; clients verify the plain JWT/JSON objects.
    ndn_server::objectify(config).await?;
    let outcome = if added.is_empty() && changed.is_empty() && removed.is_empty() {
        "renewed"
    } else {
        "published"
    };
    Ok(result(
        outcome,
        Some(signed.iat),
        Some(signed.exp),
        (added, changed, removed),
        config,
        signed.items,
    ))
}

pub fn status(config: &AppConfig) -> Result<Status> {
    let Some(claims) = load_current(config)? else {
        return Ok(Status {
            initialized: false,
            source_url: config.source_url(),
            snapshot_url: config.snapshot_url(),
            publisher: None,
            namespace: None,
            channel: None,
            snapshot_iat: None,
            snapshot_exp: None,
            expired: false,
            items: vec![],
        });
    };
    let items = claims
        .items
        .iter()
        .map(|entry| ItemSummary {
            kind: entry.kind.clone(),
            id: entry.id.clone(),
            schema_version: entry.schema_version,
            iat: entry.iat,
            obj_id: entry.obj_id.to_string(),
        })
        .collect();
    Ok(Status {
        initialized: true,
        source_url: config.source_url(),
        snapshot_url: config.snapshot_url(),
        publisher: Some(claims.publisher),
        namespace: Some(claims.namespace),
        channel: Some(claims.channel),
        snapshot_iat: Some(claims.iat),
        snapshot_exp: Some(claims.exp),
        expired: claims.exp <= now(),
        items,
    })
}

fn result(
    outcome: &str,
    iat: Option<u64>,
    exp: Option<u64>,
    changes: (Vec<String>, Vec<String>, Vec<String>),
    config: &AppConfig,
    items: usize,
) -> PublishResult {
    let (added, changed, removed) = changes;
    PublishResult {
        outcome: outcome.into(),
        snapshot_iat: iat,
        snapshot_exp: exp,
        added,
        changed,
        removed,
        source_url: config.source_url(),
        snapshot_url: config.snapshot_url(),
        items,
    }
}

fn load_current(config: &AppConfig) -> Result<Option<SnapshotClaims>> {
    let path = config
        .publish_dir
        .join("aicc")
        .join(&config.channel)
        .join("snapshot.jwt");
    let jwt = match std::fs::read_to_string(&path) {
        Ok(value) => value,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error).with_context(|| format!("read {}", path.display())),
    };
    let (claims, _) = decode_snapshot_unverified(&jwt)
        .map_err(|error| anyhow::anyhow!("parse current snapshot {}: {error}", path.display()))?;
    if claims.namespace != "aicc" || claims.channel != config.channel {
        bail!("current snapshot namespace/channel does not match configuration");
    }
    Ok(Some(claims))
}

fn item_summary(item: &FeedItem) -> ItemSummary {
    ItemSummary {
        kind: item.header.kind.clone(),
        id: item.header.id.clone(),
        schema_version: item.header.schema_version,
        iat: item.header.iat,
        obj_id: item.obj_id.to_string(),
    }
}

fn diff(
    desired: &[ItemSummary],
    current: Option<&SnapshotClaims>,
) -> (Vec<String>, Vec<String>, Vec<String>) {
    let wanted = desired
        .iter()
        .map(|v| (format!("{}/{}", v.kind, v.id), v.obj_id.clone()))
        .collect::<BTreeMap<_, _>>();
    let existing = current
        .into_iter()
        .flat_map(|v| &v.items)
        .map(|v| (format!("{}/{}", v.kind, v.id), v.obj_id.to_string()))
        .collect::<BTreeMap<_, _>>();
    let wk = wanted.keys().cloned().collect::<BTreeSet<_>>();
    let ek = existing.keys().cloned().collect::<BTreeSet<_>>();
    let added = wk.difference(&ek).cloned().collect();
    let removed = ek.difference(&wk).cloned().collect();
    let changed = wk
        .intersection(&ek)
        .filter(|key| wanted[*key] != existing[*key])
        .cloned()
        .collect();
    (added, changed, removed)
}

fn keys(values: &[ItemKey]) -> Vec<String> {
    values.iter().map(ToString::to_string).collect()
}
fn now() -> u64 {
    system_clock()()
}

fn pad_for_local_link(path: &Path) -> Result<()> {
    const MIN_BYTES: u64 = 12 * 1024;
    let len = std::fs::metadata(path)?.len();
    if len < MIN_BYTES {
        let mut file = OpenOptions::new().append(true).open(path)?;
        let padding = vec![b' '; (MIN_BYTES - len) as usize];
        file.write_all(&padding)?;
        file.sync_all()?;
    }
    Ok(())
}

struct PublishLock {
    path: PathBuf,
}
impl PublishLock {
    fn acquire(dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(dir)?;
        let path = dir.join("publish.lock");
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)
            .with_context(|| {
                format!("acquire {}; another publish may be running", path.display())
            })?;
        writeln!(file, "{}", std::process::id())?;
        file.sync_all()?;
        Ok(Self { path })
    }
}
impl Drop for PublishLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(not(windows))]
pub fn atomic_replace(source: &Path, destination: &Path) -> Result<()> {
    std::fs::rename(source, destination)?;
    Ok(())
}

#[cfg(windows)]
pub fn atomic_replace(source: &Path, destination: &Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    const REPLACE: u32 = 0x1;
    const WRITE_THROUGH: u32 = 0x8;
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
            REPLACE | WRITE_THROUGH,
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
    use tempfile::tempdir;

    #[tokio::test]
    async fn doubao_agent_plan_example_publishes_a_verifiable_feed() {
        let temp = tempdir().unwrap();
        let config = AppConfig {
            host: "metadata.example.com".into(),
            inbox_dir: temp.path().join("inbox"),
            publish_dir: temp.path().join("public"),
            state_dir: temp.path().join("state"),
            store_layout_path: temp.path().join("store-layout.json"),
            store_dir: temp.path().join("store"),
            signing_key_path: temp.path().join("feed.pem"),
            signing_kid: "did:web:example.com#feed-1".into(),
            publisher: "did:web:example.com".into(),
            channel: "stable".into(),
            snapshot_exp_days: 30,
        };
        config.create_layout().unwrap();
        config.write_feed_layout().unwrap();
        config.write_store_layout().unwrap();
        std::fs::write(
            &config.signing_key_path,
            // RFC 8032 test vector 1, wrapped as PKCS#8. For tests only.
            "-----BEGIN PRIVATE KEY-----\nMC4CAQAwBQYDK2VwBCIEIJ1hsZ3v/VpguoRK9JLsLMREScVpezJpGXA7rAMcrn9g\n-----END PRIVATE KEY-----\n",
        )
        .unwrap();
        let examples = [
            (
                "known-providers/doubao.known-provider.json",
                include_bytes!("../examples/inbox/known-providers/doubao.known-provider.json")
                    .as_slice(),
            ),
            (
                "models/doubao.model.json",
                include_bytes!("../examples/inbox/models/doubao.model.json").as_slice(),
            ),
            (
                "providers/doubao-agent-plan.provider.json",
                include_bytes!("../examples/inbox/providers/doubao-agent-plan.provider.json")
                    .as_slice(),
            ),
        ];
        for (path, content) in examples {
            std::fs::write(config.inbox_dir.join(path), content).unwrap();
        }

        let changes = update_lock(&config).unwrap();
        assert_eq!(
            changes.added,
            [
                "known_provider/doubao",
                "model_driver/doubao",
                "provider_rules/doubao-agent-plan"
            ]
        );

        let unchanged = update_lock(&config).unwrap();
        assert!(unchanged.added.is_empty());
        assert!(unchanged.changed.is_empty());
        assert!(unchanged.removed.is_empty());

        let published = publish(&config, false, false).await.unwrap();
        assert_eq!(published.outcome, "published");
        assert_eq!(published.added, changes.added);
        assert_eq!(published.items, 3);
        let publisher = serde_json::from_value(serde_json::json!({
            "did": config.publisher,
            "keys": [{
                "kid": config.signing_kid,
                "jwk": {
                    "kty": "OKP",
                    "crv": "Ed25519",
                    "x": "11qYAYKxCrfVS_7TyWQHOg7hcvPapiMlrwIaaPcHURo"
                }
            }],
            "trust": { "aicc": 50 }
        }))
        .unwrap();
        let trust = config_feed::TrustTable::new([publisher]);
        let report = config_feed::verify_folder(&config.publish_dir, &trust, now());
        assert!(report.is_ok(), "{report:?}");
        assert_eq!(report.snapshots[0].items, 3);

        let snapshot = load_current(&config).unwrap().unwrap();
        for (entry, (_, source)) in snapshot.items.iter().zip(examples) {
            let path = config.publish_dir.join("aicc").join(&entry.path);
            let item = config_feed::parse_item(&std::fs::read(path).unwrap()).unwrap();
            let original = serde_json::from_slice(source).unwrap();
            assert_eq!(
                config_feed::content_obj_id(&item.content).unwrap(),
                config_feed::content_obj_id(&original).unwrap(),
                "content hash changed for {}/{}",
                entry.kind,
                entry.id,
            );
        }
    }
}
