use super::{
    is_env_key, login_entries, login_env_names, safe_endpoint_env_key, safe_model_env_key,
};
use crate::plan::{self, WriteOptions, MASK};
use secrethub_core::VaultService;
use secrethub_exporter::{parse_env_entries, EnvEntry};
use secrethub_storage::SecretMetadata;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::OnceLock;

#[derive(Debug, Serialize)]
pub struct Preview {
    revision: String,
    entries: Vec<PreviewEntry>,
}

#[derive(Debug, Serialize)]
struct Candidate {
    id: String,
    name: String,
}

#[derive(Debug, Serialize)]
struct PreviewEntry {
    original_key: String,
    key: String,
    value: &'static str,
    source: &'static str,
    secret_id: Option<String>,
    candidates: Vec<Candidate>,
}

#[derive(Deserialize)]
struct SaveEntry {
    original_key: String,
    key: String,
    value: String,
    source: String,
    secret_id: Option<String>,
}

#[derive(Deserialize)]
pub struct SaveRequest {
    pub directory: String,
    revision: String,
    entries: Vec<SaveEntry>,
}

pub(crate) fn read_current(directory: &Path) -> Result<(String, Option<String>), String> {
    static SALT: OnceLock<uuid::Uuid> = OnceLock::new();
    let path = directory.join(".env");
    let contents = plan::snapshot(&path).map_err(|error| error.message)?;
    let revision = Sha256::new()
        .chain_update(directory.as_os_str().as_encoded_bytes())
        .chain_update([0, u8::from(contents.is_some())])
        .chain_update(contents.as_deref().unwrap_or_default())
        .chain_update(SALT.get_or_init(uuid::Uuid::new_v4).as_bytes())
        .finalize();
    Ok((format!("{revision:x}"), contents))
}

fn parse(contents: &str) -> Result<Vec<EnvEntry>, String> {
    let entries = parse_env_entries(contents)
        .map_err(|_| "invalid .env syntax; check the file before editing")?;
    let mut seen = HashSet::new();
    if entries.iter().any(|entry| !seen.insert(&entry.key)) {
        return Err("duplicate variable in .env; resolve it before editing".into());
    }
    Ok(entries)
}

fn sources<'metadata>(
    vault: &VaultService,
    metadata: &'metadata [SecretMetadata],
    entries: &[EnvEntry],
) -> Result<HashMap<String, Vec<&'metadata SecretMetadata>>, String> {
    let mut matches: HashMap<_, Vec<_>> = entries
        .iter()
        .map(|entry| (entry.key.clone(), Vec::new()))
        .collect();
    if matches.is_empty() {
        return Ok(matches);
    }
    for item in metadata.iter().filter(|item| item.ai_visible()) {
        let mut add = |key: &str| {
            if let Some(candidates) = matches.get_mut(key) {
                candidates.push(item);
            }
        };
        match item.value_type.as_str() {
            "env_group" => {
                for variable in vault
                    .group_variables(&item.id)
                    .map_err(|error| error.to_string())?
                {
                    add(&variable.name);
                }
            }
            "login" if is_env_key(&item.env_key) => {
                for name in login_env_names(&item.env_key) {
                    add(&name);
                }
            }
            _ if !item.is_json_item() => {
                add(&item.env_key);
                if !item.model_id.trim().is_empty() {
                    add(&safe_model_env_key(item));
                }
                if !item.endpoint_url.trim().is_empty() {
                    add(&safe_endpoint_env_key(item));
                }
            }
            _ => {}
        }
    }
    Ok(matches)
}

pub(super) fn preview(vault: &VaultService, directory: &Path) -> Result<Preview, String> {
    let metadata = vault.list_metadata().map_err(|error| error.to_string())?;
    let (revision, contents) = read_current(directory)?;
    let parsed = parse(contents.as_deref().unwrap_or_default())?;
    let mut matches = sources(vault, &metadata, &parsed)?;
    let mut entries = Vec::with_capacity(parsed.len());
    for entry in parsed {
        let items = matches.remove(&entry.key).unwrap_or_default();
        let (source, secret_id) = match items.as_slice() {
            [] => ("existing", None),
            [only] => ("managed", Some(only.id.clone())),
            _ => ("ambiguous", None),
        };
        let mut seen = HashSet::new();
        let candidates = items
            .into_iter()
            .map(|item| {
                if !seen.insert(&item.id) {
                    return Err("multiple fields of one item use the same variable name");
                }
                Ok(Candidate {
                    id: item.id.clone(),
                    name: item.name.clone(),
                })
            })
            .collect::<Result<_, _>>()?;
        entries.push(PreviewEntry {
            original_key: entry.key.clone(),
            key: entry.key,
            value: MASK,
            source,
            secret_id,
            candidates,
        });
    }
    Ok(Preview { revision, entries })
}

fn managed_value(vault: &VaultService, item: &SecretMetadata, key: &str) -> Result<String, String> {
    match item.value_type.as_str() {
        "env_group" => vault
            .group_variable_value(&item.id, key)
            .map_err(|error| error.to_string()),
        "login" => login_entries(vault, item)?
            .into_iter()
            .find(|entry| entry.key == key)
            .map(|entry| entry.value)
            .ok_or_else(|| "login field unavailable".into()),
        _ if item.env_key == key => vault
            .read_secret(&item.id)
            .map_err(|error| error.to_string()),
        _ if !item.model_id.trim().is_empty() && safe_model_env_key(item) == key => {
            Ok(item.model_id.clone())
        }
        _ if !item.endpoint_url.trim().is_empty() && safe_endpoint_env_key(item) == key => {
            Ok(item.endpoint_url.clone())
        }
        _ => Err("managed variable unavailable".into()),
    }
}

pub(super) fn save(
    vault: &VaultService,
    directory: &Path,
    request: SaveRequest,
) -> Result<(), String> {
    let metadata = vault.list_metadata().map_err(|error| error.to_string())?;
    let (revision, contents) = read_current(directory)?;
    if request.revision != revision {
        return Err(".env changed; reopen the editor before saving".into());
    }
    let parsed = parse(contents.as_deref().unwrap_or_default())?;
    let matches = sources(vault, &metadata, &parsed)?;
    let mut originals: HashMap<_, _> = parsed
        .into_iter()
        .map(|entry| (entry.key, entry.value))
        .collect();
    let mut keys = HashSet::new();
    let mut entries = Vec::with_capacity(request.entries.len());
    for item in request.entries {
        let key = item.key.trim();
        if key.is_empty() || !keys.insert(key.to_owned()) {
            return Err("empty or duplicate environment variable name".into());
        }
        let original = if item.original_key.is_empty() {
            None
        } else {
            Some(
                originals
                    .remove(&item.original_key)
                    .ok_or("original variable missing or repeated")?,
            )
        };
        let value = match (item.source.as_str(), item.secret_id.as_deref()) {
            ("existing", None) => original.ok_or("missing original file value")?,
            ("manual", None) => item.value,
            ("managed", Some(id)) if key == item.original_key => {
                let mut candidates = matches
                    .get(key)
                    .into_iter()
                    .flatten()
                    .filter(|candidate| candidate.id == id);
                let source = candidates
                    .next()
                    .ok_or("managed variable unavailable; reopen the editor")?;
                if candidates.next().is_some() {
                    return Err("multiple fields of one item use the same variable name".into());
                }
                managed_value(vault, source, key)?
            }
            _ => return Err("choose a valid source for each variable before saving".into()),
        };
        entries.push(EnvEntry::new(key, value));
    }
    plan::write_checked_project_env(
        directory,
        &entries,
        &WriteOptions {
            ensure_gitignore: true,
            write_example: false,
            merge_existing: false,
            replace_existing: true,
        },
        Some(contents.as_deref()),
    )
    .map_err(|error| error.message)?;
    let display_name = directory
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("project");
    vault
        .record_project(directory.to_string_lossy().as_ref(), display_name)
        .map_err(|error| error.to_string())?;
    vault
        .record_action("project_env_saved", None, "{\"source\":\"desktop\"}")
        .map_err(|error| error.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use secrethub_core::{NewGroup, NewSecretInput, NewVariable};
    use secrethub_storage::Database;
    use std::fs;

    fn vault(directory: &Path) -> VaultService {
        let mut vault =
            VaultService::open(Database::open(directory.join("test.sqlite")).unwrap()).unwrap();
        vault.setup_master("a-long-test-master-password").unwrap();
        vault
    }

    fn request(preview: &Preview) -> SaveRequest {
        serde_json::from_value(serde_json::json!({"directory":"fixture", "entries":preview.entries, "revision":preview.revision})).unwrap()
    }

    #[test]
    fn masks_disk_values_and_resolves_only_the_chosen_group_and_variable() {
        let dir = tempfile::tempdir().unwrap();
        let vault = vault(dir.path());
        let file = dir.path().join(".env");
        let original = "TOKEN=disk-token\nLOCAL=private-local\nOPENAI_MODEL=local-model\n";
        fs::write(&file, original).unwrap();
        vault
            .create_secret(NewSecretInput {
                name: "One".into(),
                provider_id: "openai".into(),
                env_key: "TOKEN".into(),
                description: String::new(),
                tags: vec![],
                value: "fake-first".into(),
            })
            .unwrap();
        let group = vault
            .create_group(NewGroup {
                name: "Two".into(),
                category: "server".into(),
                variables: vec![NewVariable {
                    name: "TOKEN".into(),
                    value: "fake-chosen".into(),
                    secret: true,
                    description: String::new(),
                }],
                notes: String::new(),
                tags: vec![],
                favorite: false,
                ai_values: false,
            })
            .unwrap();
        let preview = preview(&vault, dir.path()).unwrap();
        assert_eq!(preview.entries[0].source, "ambiguous");
        assert_eq!(preview.entries[0].candidates.len(), 2);
        assert_eq!(preview.entries[1].source, "existing");
        assert_eq!(preview.entries[2].source, "existing");
        let json = serde_json::to_string(&preview).unwrap();
        for hidden in [
            "disk-token",
            "private-local",
            "local-model",
            "fake-first",
            "fake-chosen",
        ] {
            assert!(!json.contains(hidden));
        }
        assert!(save(&vault, dir.path(), request(&preview)).is_err());
        let mut chosen = request(&preview);
        chosen.entries[0].source = "managed".into();
        chosen.entries[0].secret_id = Some(group);
        chosen.entries[0].key = "DIFFERENT".into();
        assert!(save(&vault, dir.path(), chosen).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), original);
        let mut chosen = request(&preview);
        chosen.entries[0].source = "managed".into();
        chosen.entries[0].secret_id = Some(
            preview.entries[0]
                .candidates
                .iter()
                .find(|item| item.name == "Two")
                .unwrap()
                .id
                .clone(),
        );
        chosen.entries[1].key = "RENAMED".into();
        chosen.entries[2].source = "manual".into();
        chosen.entries[2].value = String::new();
        save(&vault, dir.path(), chosen).unwrap();
        assert_eq!(
            parse(&fs::read_to_string(file).unwrap()).unwrap(),
            vec![
                EnvEntry::new("TOKEN", "fake-chosen"),
                EnvEntry::new("RENAMED", "private-local"),
                EnvEntry::new("OPENAI_MODEL", "")
            ]
        );
        assert!(dir.path().join(".gitignore").is_file());
    }

    #[test]
    fn changed_tracked_or_unreadable_env_is_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let vault = vault(dir.path());
        let file = dir.path().join(".env");
        let stale = preview(&vault, dir.path()).unwrap();
        fs::write(&file, "MALFORMED=\"fake-private").unwrap();
        assert!(!preview(&vault, dir.path())
            .unwrap_err()
            .contains("fake-private"));
        fs::write(&file, [0xff]).unwrap();
        assert!(preview(&vault, dir.path()).is_err());
        fs::write(&file, "PORT=5000\n").unwrap();
        assert!(save(&vault, dir.path(), request(&stale))
            .unwrap_err()
            .contains("changed"));
        for args in [["init", "--quiet"], ["add", ".env"]] {
            assert!(std::process::Command::new("git")
                .args(args)
                .current_dir(dir.path())
                .status()
                .unwrap()
                .success());
        }
        let current = preview(&vault, dir.path()).unwrap();
        let mut remove_all = request(&current);
        remove_all.entries.clear();
        assert!(save(&vault, dir.path(), remove_all)
            .unwrap_err()
            .contains("tracked"));
        assert_eq!(fs::read_to_string(file).unwrap(), "PORT=5000\n");
        assert!(!dir.path().join(".gitignore").exists());
    }
}
