use anyhow::{Result, bail};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};

pub const METADATA_FORMAT: &str = "buckyos.aicc.provider-driver-metadata";
pub const MANIFEST_FORMAT: &str = "buckyos.aicc.driver-metadata-manifest";
pub const INDEX_FORMAT: &str = "buckyos.aicc.driver-metadata-index";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DriverMetadataDocument {
    #[serde(default)]
    pub format: String,
    pub schema_version: u32,
    #[serde(default)]
    pub schema_revision: u32,
    pub provider_driver: String,
    pub revision_seq: u64,
    #[serde(default)]
    pub required_features: Vec<String>,
    #[serde(default)]
    pub origin_provider_aliases: BTreeMap<String, String>,
    #[serde(default)]
    pub origin_mappings: Vec<DriverOriginMapping>,
    #[serde(default)]
    pub models: Vec<DriverModelRule>,
    #[serde(default)]
    pub patterns: Vec<DriverModelRule>,
    #[serde(default)]
    pub defaults: DriverModelRule,
    #[serde(default)]
    pub variants: Vec<DriverModelVariant>,
    #[serde(default)]
    pub version_rules: Vec<DriverVersionRule>,
    #[serde(default)]
    pub signature: Option<DriverMetadataSignature>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DriverModelRule {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub pattern: Option<String>,
    #[serde(default)]
    pub model_driver: Option<String>,
    #[serde(default)]
    pub exclude: bool,
    #[serde(default)]
    pub parameter_scale: Option<String>,
    #[serde(default)]
    pub api_types: Option<Vec<String>>,
    #[serde(default)]
    pub logical_mounts: Option<Vec<String>>,
    #[serde(default)]
    pub capabilities: DriverCapabilitiesPatch,
    #[serde(default)]
    pub estimated_cost_usd: Option<f64>,
    #[serde(default)]
    pub input_token_usd: Option<f64>,
    #[serde(default)]
    pub output_token_usd: Option<f64>,
    #[serde(default)]
    pub cache_input_token_usd: Option<f64>,
    #[serde(default)]
    pub estimated_latency_ms: Option<u64>,
    #[serde(default)]
    pub quality_score: Option<f64>,
    #[serde(default)]
    pub latency_class: Option<String>,
    #[serde(default)]
    pub cost_class: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DriverVersionRule {
    #[serde(default)]
    pub family: String,
    #[serde(default)]
    pub tier: Option<String>,
    #[serde(default)]
    pub model_pattern: Option<String>,
    #[serde(default)]
    pub tier_tokens: Vec<String>,
    #[serde(default)]
    pub exclude_tier_tokens: Vec<String>,
    #[serde(default)]
    pub version_rank: DriverVersionRankRule,
    #[serde(default)]
    pub stability: DriverVersionStabilityRule,
    #[serde(default)]
    pub current_mount: Option<String>,
    #[serde(default)]
    pub version_mount: Option<String>,
    #[serde(default)]
    pub auto_mounts: Vec<String>,
    #[serde(default)]
    pub exclude_snapshot_date_suffix: bool,
    #[serde(default)]
    pub capabilities: DriverCapabilitiesPatch,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DriverVersionRankRule {
    #[serde(default)]
    pub prefix: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DriverVersionStabilityRule {
    #[serde(default)]
    pub unstable_tokens: Vec<String>,
    #[serde(default)]
    pub current_requires_stable: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DriverCapabilitiesPatch {
    #[serde(default)]
    pub streaming: Option<bool>,
    #[serde(default)]
    pub tool_call: Option<bool>,
    #[serde(default)]
    pub json_schema: Option<bool>,
    #[serde(default)]
    pub web_search: Option<bool>,
    #[serde(default)]
    pub vision: Option<bool>,
    #[serde(default)]
    pub max_context_tokens: Option<u64>,
    #[serde(default)]
    pub max_output_tokens: Option<u64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DriverModelVariant {
    pub name: String,
    #[serde(default)]
    pub model_pattern: Option<String>,
    #[serde(default)]
    pub mount_suffix: Option<String>,
    #[serde(default)]
    pub provider_options: Value,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DriverOriginMapping {
    #[serde(default)]
    pub mapping_key: String,
    #[serde(default)]
    pub priority: i32,
    #[serde(default, rename = "match")]
    pub match_rule: DriverOriginMatch,
    #[serde(default)]
    pub transforms: DriverOriginTransforms,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DriverOriginMatch {
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub regex: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DriverOriginTransforms {
    #[serde(default)]
    pub driver: Vec<DriverOriginTransform>,
    #[serde(default)]
    pub model: Vec<DriverOriginTransform>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DriverOriginTransform {
    #[serde(default)]
    pub op: String,
    #[serde(default)]
    pub table: Option<String>,
    #[serde(default)]
    pub on_missing: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DriverMetadataSignature {
    #[serde(default)]
    pub algorithm: String,
    #[serde(default)]
    pub key_id: String,
    #[serde(default)]
    pub value: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub format: String,
    pub protocol_version: u32,
    pub protocol_revision: u32,
    pub revision_seq: u64,
    pub required_features: Vec<String>,
    pub files: Vec<ManifestFile>,
    pub tombstones: Vec<Tombstone>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ManifestFile {
    pub provider_driver: String,
    pub path: String,
    pub schema_version: u32,
    pub revision_seq: u64,
    pub obj_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Tombstone {
    pub provider_driver: String,
    pub revision_seq: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Index {
    pub format: String,
    pub index_version: u32,
    pub index_revision: u32,
    pub index_revision_seq: u64,
    pub required_features: Vec<String>,
    pub tracks: Vec<Track>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Track {
    pub protocol_version: u32,
    pub protocol_revision: u32,
    pub revision_seq: u64,
    pub required_features: Vec<String>,
    pub manifest: IndexManifest,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IndexManifest {
    pub path: String,
    pub obj_id: String,
}

pub fn validate_metadata(document: &DriverMetadataDocument) -> Result<()> {
    if document.format != METADATA_FORMAT {
        bail!("unsupported provider metadata format");
    }
    if document.schema_version != 2 {
        bail!(
            "unsupported provider metadata schema_version {}",
            document.schema_version
        );
    }
    validate_driver_name(&document.provider_driver)?;
    if !document.required_features.is_empty() {
        bail!("provider metadata requires unsupported features");
    }
    for (alias, driver) in &document.origin_provider_aliases {
        trimmed(alias, "origin_provider_aliases key")?;
        trimmed(driver, "origin_provider_aliases value")?;
    }
    let mut mapping_keys = HashSet::new();
    for (index, mapping) in document.origin_mappings.iter().enumerate() {
        let location = format!("origin_mappings[{index}]");
        trimmed(&mapping.mapping_key, &format!("{location}.mapping_key"))?;
        if !mapping_keys.insert(mapping.mapping_key.to_ascii_lowercase()) {
            bail!("duplicate origin mapping key '{}'", mapping.mapping_key);
        }
        validate_origin_mapping(mapping, &location)?;
    }
    let mut ids = HashSet::new();
    for (index, rule) in document.models.iter().enumerate() {
        let id = rule
            .id
            .as_deref()
            .ok_or_else(|| anyhow::anyhow!("models[{index}].id is required"))?;
        trimmed(id, &format!("models[{index}].id"))?;
        if rule.pattern.is_some() {
            bail!("models[{index}].pattern is not allowed");
        }
        if !ids.insert(id.to_ascii_lowercase()) {
            bail!("duplicate model id '{id}'");
        }
        validate_rule(rule, &format!("models[{index}]"))?;
    }
    let mut patterns = HashSet::new();
    for (index, rule) in document.patterns.iter().enumerate() {
        let pattern = rule
            .pattern
            .as_deref()
            .ok_or_else(|| anyhow::anyhow!("patterns[{index}].pattern is required"))?;
        trimmed(pattern, &format!("patterns[{index}].pattern"))?;
        if rule.id.is_some() {
            bail!("patterns[{index}].id is not allowed");
        }
        if !patterns.insert(pattern.to_ascii_lowercase()) {
            bail!("duplicate model pattern '{pattern}'");
        }
        validate_rule(rule, &format!("patterns[{index}]"))?;
    }
    if document.defaults.id.is_some() || document.defaults.pattern.is_some() {
        bail!("defaults cannot declare id or pattern");
    }
    validate_rule(&document.defaults, "defaults")?;
    let mut names = HashSet::new();
    let mut suffixes = HashSet::new();
    for (index, variant) in document.variants.iter().enumerate() {
        trimmed(&variant.name, &format!("variants[{index}].name"))?;
        if !names.insert(variant.name.to_ascii_lowercase()) {
            bail!("duplicate variant name '{}'", variant.name);
        }
        let suffix = variant
            .mount_suffix
            .as_deref()
            .ok_or_else(|| anyhow::anyhow!("variants[{index}].mount_suffix is required"))?;
        if suffix.is_empty()
            || suffix.trim() != suffix
            || !suffix
                .bytes()
                .all(|v| v.is_ascii_alphanumeric() || matches!(v, b'-' | b'_' | b'.'))
        {
            bail!("variants[{index}].mount_suffix is invalid");
        }
        if !suffixes.insert(suffix.to_ascii_lowercase()) {
            bail!("duplicate variant mount_suffix '{suffix}'");
        }
        if !variant.provider_options.is_null() && !variant.provider_options.is_object() {
            bail!("variants[{index}].provider_options must be null or an object");
        }
    }
    for (index, rule) in document.version_rules.iter().enumerate() {
        trimmed(&rule.family, &format!("version_rules[{index}].family"))?;
        optional_trimmed(
            rule.tier.as_deref(),
            &format!("version_rules[{index}].tier"),
        )?;
        optional_trimmed(
            rule.model_pattern.as_deref(),
            &format!("version_rules[{index}].model_pattern"),
        )?;
        optional_trimmed(
            rule.current_mount.as_deref(),
            &format!("version_rules[{index}].current_mount"),
        )?;
        optional_trimmed(
            rule.version_mount.as_deref(),
            &format!("version_rules[{index}].version_mount"),
        )?;
        string_list(
            &rule.tier_tokens,
            &format!("version_rules[{index}].tier_tokens"),
        )?;
        string_list(
            &rule.exclude_tier_tokens,
            &format!("version_rules[{index}].exclude_tier_tokens"),
        )?;
        string_list(
            &rule.auto_mounts,
            &format!("version_rules[{index}].auto_mounts"),
        )?;
        validate_capabilities(&rule.capabilities, &format!("version_rules[{index}]"))?;
    }
    Ok(())
}

fn validate_origin_mapping(mapping: &DriverOriginMapping, location: &str) -> Result<()> {
    if mapping.match_rule.source != "provider_model_id" {
        bail!("{location}.match.source is unsupported");
    }
    trimmed(
        &mapping.match_rule.regex,
        &format!("{location}.match.regex"),
    )?;
    let regex = Regex::new(&mapping.match_rule.regex)
        .map_err(|err| anyhow::anyhow!("{location}.match.regex is invalid: {err}"))?;
    let capture_names = regex.capture_names().flatten().collect::<HashSet<_>>();
    if !capture_names.contains("driver") || !capture_names.contains("model") {
        bail!("{location}.match.regex must define driver and model captures");
    }
    validate_origin_transforms(
        &mapping.transforms.driver,
        &format!("{location}.transforms.driver"),
    )?;
    validate_origin_transforms(
        &mapping.transforms.model,
        &format!("{location}.transforms.model"),
    )
}

fn validate_origin_transforms(values: &[DriverOriginTransform], location: &str) -> Result<()> {
    for (index, transform) in values.iter().enumerate() {
        let item = format!("{location}[{index}]");
        match transform.op.as_str() {
            "trim" | "lowercase" => {
                if transform.table.is_some() || transform.on_missing.is_some() {
                    bail!("{item} has unsupported options");
                }
            }
            "alias" => {
                if transform.table.as_deref() != Some("origin_provider_aliases")
                    || transform.on_missing.as_deref().unwrap_or("keep") != "keep"
                {
                    bail!("{item} has unsupported alias options");
                }
            }
            _ => bail!("{item}.op is unsupported"),
        }
    }
    Ok(())
}

pub fn validate_driver_name(value: &str) -> Result<()> {
    if value.is_empty()
        || value.len() > 64
        || !value
            .bytes()
            .all(|v| v.is_ascii_lowercase() || v.is_ascii_digit() || v == b'-')
    {
        bail!("provider_driver '{value}' is invalid");
    }
    Ok(())
}

fn validate_rule(rule: &DriverModelRule, location: &str) -> Result<()> {
    optional_trimmed(
        rule.model_driver.as_deref(),
        &format!("{location}.model_driver"),
    )?;
    optional_trimmed(
        rule.parameter_scale.as_deref(),
        &format!("{location}.parameter_scale"),
    )?;
    if let Some(api_types) = rule.api_types.as_ref() {
        if api_types.is_empty() {
            bail!("{location}.api_types cannot be empty");
        }
        string_list(api_types, &format!("{location}.api_types"))?;
        for value in api_types {
            if ![
                "llm",
                "image.txt2img",
                "image.img2img",
                "embedding.text",
                "embedding.multimodal",
                "rerank",
                "image.inpaint",
                "image.upscale",
                "image.bg_remove",
                "vision.ocr",
                "vision.caption",
                "vision.detect",
                "vision.segment",
                "audio.tts",
                "audio.asr",
                "audio.music",
                "audio.enhance",
                "video.txt2video",
                "video.img2video",
                "video.video2video",
                "video.extend",
                "video.upscale",
                "agent.computer_use",
            ]
            .contains(&value.as_str())
            {
                bail!("{location}.api_types contains unsupported value '{value}'");
            }
        }
    }
    if let Some(mounts) = rule.logical_mounts.as_ref() {
        string_list(mounts, &format!("{location}.logical_mounts"))?;
    }
    if rule
        .estimated_cost_usd
        .is_some_and(|value| !value.is_finite() || value < 0.0)
    {
        bail!("{location}.estimated_cost_usd is invalid");
    }
    for (name, value) in [
        ("input_token_usd", rule.input_token_usd),
        ("output_token_usd", rule.output_token_usd),
        ("cache_input_token_usd", rule.cache_input_token_usd),
    ] {
        if value.is_some_and(|value| !value.is_finite() || value < 0.0) {
            bail!("{location}.{name} is invalid");
        }
    }
    if rule
        .quality_score
        .is_some_and(|value| !value.is_finite() || !(0.0..=1.0).contains(&value))
    {
        bail!("{location}.quality_score is invalid");
    }
    validate_capabilities(&rule.capabilities, location)?;
    if let Some(value) = rule.latency_class.as_deref()
        && !["fast", "normal", "slow", "unknown"].contains(&value)
    {
        bail!("{location}.latency_class is invalid");
    }
    if let Some(value) = rule.cost_class.as_deref()
        && !["low", "medium", "high", "unknown"].contains(&value)
    {
        bail!("{location}.cost_class is invalid");
    }
    Ok(())
}

fn validate_capabilities(capabilities: &DriverCapabilitiesPatch, location: &str) -> Result<()> {
    if capabilities.max_context_tokens == Some(0) || capabilities.max_output_tokens == Some(0) {
        bail!("{location}.capability token limits must be positive");
    }
    Ok(())
}

fn optional_trimmed(value: Option<&str>, location: &str) -> Result<()> {
    if let Some(value) = value {
        trimmed(value, location)?;
    }
    Ok(())
}

fn trimmed(value: &str, location: &str) -> Result<()> {
    if value.is_empty() || value.trim() != value {
        bail!("{location} must be a non-empty trimmed string");
    }
    Ok(())
}

fn string_list(values: &[String], location: &str) -> Result<()> {
    let mut unique = HashSet::new();
    for value in values {
        trimmed(value, location)?;
        if !unique.insert(value.to_ascii_lowercase()) {
            bail!("{location} contains duplicate value '{value}'");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_schema_v2_extended_fields() {
        let document: DriverMetadataDocument = serde_json::from_value(serde_json::json!({
            "format": METADATA_FORMAT,
            "schema_version": 2,
            "schema_revision": 0,
            "provider_driver": "openrouter",
            "revision_seq": 1,
            "required_features": [],
            "origin_provider_aliases": {"google": "google-gemini"},
            "origin_mappings": [{
                "mapping_key": "provider-path",
                "priority": 100,
                "match": {
                    "source": "provider_model_id",
                    "regex": "^(?<driver>[^/]+)/(?<model>.+)$"
                },
                "transforms": {
                    "driver": [
                        {"op": "lowercase"},
                        {
                            "op": "alias",
                            "table": "origin_provider_aliases",
                            "on_missing": "keep"
                        }
                    ],
                    "model": [{"op": "trim"}]
                }
            }],
            "models": [{
                "id": "openai/gpt-test",
                "input_token_usd": 0.000001,
                "output_token_usd": 0.000002,
                "cache_input_token_usd": 0.0000005
            }],
            "patterns": [],
            "defaults": {},
            "variants": [{
                "name": "reasoning.high",
                "model_pattern": "openai/*",
                "mount_suffix": "reasoning-high",
                "provider_options": {"reasoning": {"effort": "high"}}
            }],
            "version_rules": []
        }))
        .unwrap();

        validate_metadata(&document).unwrap();
    }

    #[test]
    fn rejects_schema_v1() {
        let document = DriverMetadataDocument {
            format: METADATA_FORMAT.to_string(),
            schema_version: 1,
            provider_driver: "openai".to_string(),
            revision_seq: 1,
            ..Default::default()
        };

        assert!(validate_metadata(&document).is_err());
    }

    #[test]
    fn rejects_invalid_v2_origin_mapping_and_pricing() {
        let mut document = DriverMetadataDocument {
            format: METADATA_FORMAT.to_string(),
            schema_version: 2,
            provider_driver: "openrouter".to_string(),
            revision_seq: 1,
            ..Default::default()
        };
        document.origin_mappings.push(DriverOriginMapping {
            mapping_key: "broken".to_string(),
            match_rule: DriverOriginMatch {
                source: "provider_model_id".to_string(),
                regex: "^(?<driver>[^/]+)$".to_string(),
            },
            ..Default::default()
        });
        assert!(validate_metadata(&document).is_err());

        document.origin_mappings.clear();
        document.defaults.input_token_usd = Some(-1.0);
        assert!(validate_metadata(&document).is_err());
    }
}
