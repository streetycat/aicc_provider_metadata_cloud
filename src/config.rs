use anyhow::{Context, Result, bail};
use jsonwebtoken::EncodingKey;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppConfig {
    pub host: String,
    pub listen_port: u16,
    pub inbox_dir: PathBuf,
    pub publish_dir: PathBuf,
    pub state_dir: PathBuf,
    pub store_layout_path: PathBuf,
    pub store_dir: PathBuf,
    pub signing_key_path: PathBuf,
    pub signing_kid: String,
    #[serde(default = "default_ndn_scan_interval_secs")]
    pub ndn_scan_interval_secs: u64,
}

fn default_ndn_scan_interval_secs() -> u64 {
    10
}

impl AppConfig {
    pub fn for_installation(
        config_path: &Path,
        data_dir: PathBuf,
        host: String,
        signing_key_path: PathBuf,
        signing_kid: String,
        listen_port: u16,
    ) -> Result<Self> {
        let config_path = absolute_from_current(config_path.to_path_buf())?;
        let base = config_path
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
            .canonicalize()
            .unwrap_or_else(|_| {
                config_path
                    .parent()
                    .unwrap_or_else(|| Path::new("."))
                    .to_path_buf()
            });
        let data_dir = absolute_from_current(data_dir)?;
        let signing_key_path = absolute_from_current(signing_key_path)?;
        let config = Self {
            host,
            listen_port,
            inbox_dir: data_dir.join("inbox"),
            publish_dir: data_dir.join("public"),
            state_dir: data_dir.join("state"),
            store_layout_path: base.join("store_layout.json"),
            store_dir: data_dir.join("named-store"),
            signing_key_path,
            signing_kid,
            ndn_scan_interval_secs: default_ndn_scan_interval_secs(),
        };
        config.validate_values()?;
        Ok(config)
    }

    pub fn load(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path)?;
        let mut config: Self = serde_json::from_slice(&bytes)?;
        let base = path.parent().unwrap_or_else(|| Path::new("."));
        config.inbox_dir = resolve(base, config.inbox_dir);
        config.publish_dir = resolve(base, config.publish_dir);
        config.state_dir = resolve(base, config.state_dir);
        config.store_layout_path = resolve(base, config.store_layout_path);
        config.store_dir = resolve(base, config.store_dir);
        config.signing_key_path = resolve(base, config.signing_key_path);
        config.validate_values()?;
        Ok(config)
    }

    pub fn write(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        write_new_or_replace(path, &serde_json::to_vec_pretty(self)?)
    }

    pub fn write_store_layout(&self) -> Result<()> {
        let value = json!({
            "epoch": 1,
            "stores": [{
                "store_id": "provider-metadata-cloud",
                "path": self.store_dir,
                "weight": 1,
                "enabled": true,
                "readonly": false
            }]
        });
        write_new_or_replace(&self.store_layout_path, &serde_json::to_vec_pretty(&value)?)
    }

    pub fn create_layout(&self) -> Result<()> {
        for path in [
            &self.inbox_dir,
            &self.publish_dir,
            &self.state_dir,
            &self.store_dir,
        ] {
            std::fs::create_dir_all(path)
                .with_context(|| format!("create directory {}", path.display()))?;
        }
        std::fs::create_dir_all(self.publish_dir.join("aicc/driver-metadata/v1/providers"))?;
        Ok(())
    }

    pub fn validate_runtime(&self) -> Result<()> {
        self.validate_values()?;
        self.create_layout()?;
        if !self.store_layout_path.is_file() {
            bail!(
                "named-store layout does not exist: {}",
                self.store_layout_path.display()
            );
        }
        let key = std::fs::read(&self.signing_key_path)
            .with_context(|| format!("read signing key {}", self.signing_key_path.display()))?;
        EncodingKey::from_ed_pem(&key).context("signing key is not an Ed25519 PEM private key")?;
        Ok(())
    }

    pub fn source_url(&self) -> String {
        format!("https://{}/aicc/driver-metadata/index.json", self.host)
    }

    fn validate_values(&self) -> Result<()> {
        if self.host.is_empty()
            || self.host.len() > 253
            || !self.host.bytes().all(|value| {
                value.is_ascii_lowercase() || value.is_ascii_digit() || matches!(value, b'-' | b'.')
            })
            || self.host.split('.').any(|label| {
                label.is_empty()
                    || label.len() > 63
                    || label.starts_with('-')
                    || label.ends_with('-')
            })
        {
            bail!("host must be a lowercase ASCII DNS hostname");
        }
        if self.listen_port == 0 {
            bail!("listen_port must be non-zero");
        }
        if self.signing_kid.trim() != self.signing_kid || self.signing_kid.is_empty() {
            bail!("signing_kid must be a non-empty trimmed string");
        }
        if self.ndn_scan_interval_secs == 0 {
            bail!("ndn_scan_interval_secs must be non-zero");
        }
        Ok(())
    }
}

fn absolute_from_current(value: PathBuf) -> Result<PathBuf> {
    if value.is_absolute() {
        Ok(value)
    } else {
        Ok(std::env::current_dir()?.join(value))
    }
}

fn resolve(base: &Path, value: PathBuf) -> PathBuf {
    if value.is_absolute() {
        value
    } else {
        base.join(value)
    }
}

fn write_new_or_replace(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("path has no parent: {}", path.display()))?;
    std::fs::create_dir_all(parent)?;
    let temp = parent.join(format!(
        ".{}.{}.tmp",
        path.file_name()
            .and_then(|v| v.to_str())
            .unwrap_or("config"),
        std::process::id()
    ));
    let mut file = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(&temp)?;
    file.write_all(bytes)?;
    file.write_all(b"\n")?;
    file.sync_all()?;
    drop(file);
    crate::publisher::atomic_replace(&temp, path)?;
    Ok(())
}
