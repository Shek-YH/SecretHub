//! Mixed-selection export (design section 2): API keys, developer secrets, config groups (with
//! variable subsets) and dev-use logins go into one project's `.env` after a preview that
//! shows name, source, state and (for plain values only) the value. Secret values are decrypted
//! only inside `export_apply_v2`, right before writing.

use super::commands::{
    entries_from_metadata, group_export_fields, login_env_names, selected_entries_from_metadata,
    touch_activity, vault_from_state,
};
use super::plan::{self, WriteOptions, MASK};
use super::AppState;
use secrethub_core::VaultService;
use secrethub_exporter::{detect_conflicts, validate_export_directory};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use tauri::State;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportSelection {
    pub secret_id: String,
    /// Config groups only; `None` means every variable.
    #[serde(default)]
    pub variables: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportRequestV2 {
    pub directory: String,
    pub selections: Vec<ExportSelection>,
    /// Variables the user chose not to overwrite (or to skip) in the target `.env`.
    #[serde(default)]
    pub skip_keys: Vec<String>,
}

/// One variable that would be written.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExportRow {
    pub key: String,
    pub secret_id: String,
    /// Name of the item the variable comes from (display only).
    pub source_name: String,
    pub secret: bool,
    /// Masked for secret values, the value itself for plain ones.
    pub display: String,
    /// `new` | `overwrite` | `conflict` (the same name comes from two selected items).
    pub status: &'static str,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExportPreviewV2 {
    pub rows: Vec<ExportRow>,
    pub revision: String,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExportOutcomeV2 {
    pub written: Vec<String>,
    pub skipped: Vec<String>,
}

/// A row with its real value; never leaves this module.
struct Resolved {
    row: ExportRow,
    value: String,
    /// Comment lines above the variable (group name, purpose); never a value.
    comment: Option<String>,
    /// First variable of its item: a blank line separates it from the previous item.
    starts_item: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Preview,
    Apply,
}

fn resolve_rows(
    vault: &VaultService,
    selections: &[ExportSelection],
    phase: Phase,
) -> Result<Vec<Resolved>, String> {
    if selections.is_empty() {
        return Err("select at least one secret".to_owned());
    }
    let mut seen_ids = HashSet::new();
    let mut resolved = Vec::new();
    for selection in selections {
        if !seen_ids.insert(selection.secret_id.as_str()) {
            return Err("the same item is selected twice".to_owned());
        }
        let item = vault
            .get_metadata(&selection.secret_id)
            .map_err(|error| error.to_string())?
            .ok_or_else(|| "secret not found".to_owned())?;
        if !item.ai_visible() {
            return Err(super::commands::UNAVAILABLE.to_owned());
        }
        if selection.variables.is_some() && item.value_type != "env_group" {
            return Err("variables are only allowed for config groups".to_owned());
        }
        if phase == Phase::Preview
            && !vault
                .has_secret_value(&item.id)
                .map_err(|error| error.to_string())?
        {
            return Err("missing secret payload".into());
        }
        let secrets: Vec<(String, String, bool, Option<String>)> = if item.value_type == "env_group"
        {
            let requested = selection
                .variables
                .as_ref()
                .map(|names| names.iter().map(String::as_str).collect::<HashSet<_>>());
            if let (Some(names), Some(unique)) = (&selection.variables, &requested) {
                if unique.len() != names.len() {
                    return Err("a config group variable is selected more than once".into());
                }
            }
            if phase == Phase::Preview {
                let variables: Vec<_> = vault
                    .group_variables(&item.id)
                    .map_err(|error| error.to_string())?
                    .into_iter()
                    .filter(|row| {
                        requested
                            .as_ref()
                            .is_none_or(|names| names.contains(row.name.as_str()))
                    })
                    .map(|row| {
                        (
                            row.name,
                            if row.secret {
                                String::new()
                            } else {
                                row.plain_value
                            },
                            row.secret,
                            None,
                        )
                    })
                    .collect();
                if requested.is_some_and(|names| names.len() != variables.len()) {
                    return Err("config group variable not found".into());
                }
                variables
            } else {
                group_export_fields(vault, &item, selection.variables.as_deref())?
                    .into_iter()
                    .map(|(entry, secret)| (entry.key, entry.value, secret, entry.comment))
                    .collect()
            }
        } else {
            let entries = match phase {
                Phase::Apply => entries_from_metadata(
                    vault,
                    std::slice::from_ref(&item),
                    std::slice::from_ref(&selection.secret_id),
                    true,
                )?,
                Phase::Preview if item.value_type == "login" => {
                    if !plan::valid_env_name(&item.env_key) {
                        return Err(super::commands::UNAVAILABLE.to_owned());
                    }
                    login_env_names(&item.env_key)
                        .into_iter()
                        .map(|name| secrethub_exporter::EnvEntry::new(name, ""))
                        .collect()
                }
                Phase::Preview => {
                    let models = vault
                        .list_capability_models(&item.id)
                        .map_err(|error| error.to_string())?;
                    selected_entries_from_metadata(&item, String::new(), &models)
                }
            };
            entries
                .into_iter()
                .map(|entry| {
                    let secret = item.value_type == "login" || entry.key == item.env_key;
                    (entry.key, entry.value, secret, entry.comment)
                })
                .collect()
        };
        if secrets.is_empty() {
            return Err("a selected item has no exportable variables".to_owned());
        }
        for (position, (key, value, secret, comment)) in secrets.into_iter().enumerate() {
            resolved.push(Resolved {
                comment,
                starts_item: position == 0,
                row: ExportRow {
                    key,
                    secret_id: item.id.clone(),
                    source_name: item.name.clone(),
                    secret,
                    display: if secret {
                        MASK.to_owned()
                    } else {
                        value.clone()
                    },
                    status: "new",
                },
                value,
            });
        }
    }
    Ok(resolved)
}

/// Marks overwrites (the name is already in the target `.env`) and internal conflicts. A name that
/// is skipped is ignored on both counts.
fn classify(
    resolved: &mut [Resolved],
    existing_env: &str,
    skip: &HashSet<String>,
) -> Result<(), String> {
    let desired: Vec<_> = resolved
        .iter()
        .map(|item| secrethub_exporter::EnvEntry::new(&item.row.key, ""))
        .collect();
    let existing: HashSet<String> = detect_conflicts(existing_env, &desired)
        .map_err(|_| "existing .env could not be parsed; fix its syntax first".to_owned())?
        .into_iter()
        .collect();
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for item in resolved.iter() {
        *counts.entry(item.row.key.as_str()).or_default() += 1;
    }
    let duplicated: HashSet<String> = counts
        .into_iter()
        .filter(|(key, count)| *count > 1 && !skip.contains(*key))
        .map(|(key, _)| key.to_owned())
        .collect();
    for item in resolved.iter_mut() {
        item.row.status = if duplicated.contains(&item.row.key) {
            "conflict"
        } else if existing.contains(&item.row.key) {
            "overwrite"
        } else {
            "new"
        };
    }
    Ok(())
}

fn preview_revision(
    file_revision: &str,
    rows: &[Resolved],
    skip: &[String],
) -> Result<String, String> {
    let mut digest = Sha256::new().chain_update(file_revision);
    serde_json::to_writer(&mut digest, skip).map_err(|error| error.to_string())?;
    for entry in rows {
        serde_json::to_writer(&mut digest, &entry.row).map_err(|error| error.to_string())?;
    }
    Ok(format!("{:x}", digest.finalize()))
}

pub(crate) fn preview(
    vault: &VaultService,
    request: &ExportRequestV2,
) -> Result<ExportPreviewV2, String> {
    let directory = validate_export_directory(Path::new(&request.directory))
        .map_err(|error| error.to_string())?;
    let mut resolved = resolve_rows(vault, &request.selections, Phase::Preview)?;
    let skip: HashSet<String> = request.skip_keys.iter().cloned().collect();
    let (file_revision, contents) = super::commands::project_env::read_current(&directory)?;
    classify(
        &mut resolved,
        contents.as_deref().unwrap_or_default(),
        &skip,
    )?;
    Ok(ExportPreviewV2 {
        revision: preview_revision(&file_revision, &resolved, &request.skip_keys)?,
        rows: resolved.into_iter().map(|item| item.row).collect(),
    })
}

#[cfg(test)]
pub(crate) fn apply(
    vault: &VaultService,
    request: &ExportRequestV2,
) -> Result<ExportOutcomeV2, String> {
    apply_checked(vault, request, &preview(vault, request)?.revision)
}

fn apply_checked(
    vault: &VaultService,
    request: &ExportRequestV2,
    revision: &str,
) -> Result<ExportOutcomeV2, String> {
    let directory = validate_export_directory(Path::new(&request.directory))
        .map_err(|error| error.to_string())?;
    let mut resolved = resolve_rows(vault, &request.selections, Phase::Apply)?;
    let skip: HashSet<String> = request.skip_keys.iter().cloned().collect();
    let (file_revision, contents) = super::commands::project_env::read_current(&directory)?;
    classify(
        &mut resolved,
        contents.as_deref().unwrap_or_default(),
        &skip,
    )?;
    if preview_revision(&file_revision, &resolved, &request.skip_keys)? != revision {
        return Err("project file or export selection changed; preview again".into());
    }
    if resolved.iter().any(|item| item.row.status == "conflict") {
        return Err("the same variable name comes from more than one selected item".to_owned());
    }
    let mut entries = Vec::new();
    let mut skipped = Vec::new();
    let mut audited = Vec::new();
    for item in resolved {
        if skip.contains(&item.row.key) {
            skipped.push(item.row.key);
            continue;
        }
        if !audited.contains(&item.row.secret_id) {
            audited.push(item.row.secret_id.clone());
        }
        let mut entry = secrethub_exporter::EnvEntry::new(item.row.key, item.value);
        entry.comment = item.comment;
        entry.separator_before = item.starts_item && !entries.is_empty();
        entries.push(entry);
    }
    if entries.is_empty() {
        return Err("nothing to export".to_owned());
    }
    plan::write_checked_project_env(
        &directory,
        &entries,
        &WriteOptions {
            ensure_gitignore: true,
            write_example: true,
            merge_existing: true,
            replace_existing: false,
        },
        Some(contents.as_deref()),
    )
    .map_err(|error| error.message)?;
    let display_name = directory
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("project");
    // The files are written; bookkeeping failures must not turn this into a failed export.
    let _ = vault.record_project(directory.to_string_lossy().as_ref(), display_name);
    for id in audited {
        let _ = vault.record_action("env_exported", Some(&id), "{\"source\":\"desktop\"}");
    }
    Ok(ExportOutcomeV2 {
        written: entries.into_iter().map(|entry| entry.key).collect(),
        skipped,
    })
}

#[tauri::command]
pub fn export_preview_v2(
    request: ExportRequestV2,
    state: State<'_, AppState>,
) -> Result<ExportPreviewV2, String> {
    touch_activity(&state)?;
    let guard = vault_from_state(&state)?;
    let vault = guard
        .as_ref()
        .ok_or_else(|| "vault unavailable".to_owned())?;
    preview(vault, &request)
}

#[tauri::command]
pub fn export_apply_v2(
    request: ExportRequestV2,
    revision: String,
    state: State<'_, AppState>,
) -> Result<ExportOutcomeV2, String> {
    touch_activity(&state)?;
    let guard = vault_from_state(&state)?;
    let vault = guard
        .as_ref()
        .ok_or_else(|| "vault unavailable".to_owned())?;
    apply_checked(vault, &request, &revision)
}

#[cfg(test)]
mod tests {
    use super::*;
    use secrethub_core::{NewGroup, NewSecretInput, NewVariable};
    use secrethub_storage::{Database, SecretAttributes};
    use std::fs;

    const FAKE_KEY: &str = "fake-api-key-do-not-leak";
    const FAKE_PASSWORD: &str = "fake-ssh-password";

    fn vault(directory: &Path) -> VaultService {
        let mut vault =
            VaultService::open(Database::open(directory.join("vault.sqlite")).unwrap()).unwrap();
        vault.setup_master("a-long-test-master-password").unwrap();
        vault
    }

    fn api_key(vault: &VaultService) -> String {
        vault
            .create_secret_with_attributes(
                NewSecretInput {
                    name: "Fake OpenAI".into(),
                    provider_id: "openai".into(),
                    env_key: "OPENAI_API_KEY".into(),
                    description: String::new(),
                    tags: Vec::new(),
                    value: FAKE_KEY.into(),
                },
                SecretAttributes {
                    model_id: "fake-model".into(),
                    model_env_key: "OPENAI_MODEL".into(),
                    ..Default::default()
                },
            )
            .unwrap()
    }

    fn group(vault: &VaultService, name: &str, host: &str) -> String {
        let variable = |name: &str, value: &str, secret: bool| NewVariable {
            name: name.into(),
            value: value.into(),
            secret,
            description: String::new(),
        };
        vault
            .create_group(NewGroup {
                name: name.into(),
                category: "server".into(),
                variables: vec![
                    variable("SSH_HOST", host, false),
                    variable("SSH_PASSWORD", FAKE_PASSWORD, true),
                    variable("SSH_PORT", "22", false),
                ],
                notes: String::new(),
                tags: Vec::new(),
                favorite: false,
                ai_values: true,
            })
            .unwrap()
    }

    fn selection(id: &str, variables: Option<&[&str]>) -> ExportSelection {
        ExportSelection {
            secret_id: id.to_owned(),
            variables: variables.map(|names| names.iter().map(|n| (*n).to_owned()).collect()),
        }
    }

    fn request(
        directory: &Path,
        selections: Vec<ExportSelection>,
        skip: &[&str],
    ) -> ExportRequestV2 {
        ExportRequestV2 {
            directory: directory.to_string_lossy().into_owned(),
            selections,
            skip_keys: skip.iter().map(|k| (*k).to_owned()).collect(),
        }
    }

    fn statuses(preview: &ExportPreviewV2) -> Vec<(&str, &str)> {
        preview
            .rows
            .iter()
            .map(|row| (row.key.as_str(), row.status))
            .collect()
    }

    #[test]
    fn exports_carry_group_header_purpose_and_provider_comments_but_no_values() {
        let data = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let vault = vault(data.path());
        let key = api_key(&vault);
        let server = group(&vault, "Fake server", "203.0.113.7");
        let existing = vault.group_variables(&server).unwrap();
        // Give two variables a purpose; SSH_PORT keeps none.
        let described = |name: &str, text: &str| {
            existing
                .iter()
                .find(|row| row.name == name)
                .map(|row| secrethub_core::VariableUpdate {
                    name: row.name.clone(),
                    secret: row.secret,
                    value: (!row.secret).then(|| row.plain_value.clone()),
                    from: None,
                    description: Some(text.to_owned()),
                })
        };
        let mut variables = vec![
            described("SSH_HOST", "服务器 SSH 主机").unwrap(),
            described("SSH_PASSWORD", "SSH 登录密码").unwrap(),
            described("SSH_PORT", "").unwrap(),
        ];
        variables[2].description = None;
        vault
            .update_group(
                &server,
                secrethub_core::GroupUpdate {
                    name: "Fake server".into(),
                    category: "server".into(),
                    variables,
                    notes: None,
                    tags: Vec::new(),
                    favorite: false,
                    ai_values: true,
                },
            )
            .unwrap();
        apply(
            &vault,
            &request(
                project.path(),
                vec![
                    selection(&key, None),
                    selection(&server, Some(&["SSH_PASSWORD", "SSH_PORT"])),
                ],
                &[],
            ),
        )
        .unwrap();
        let example = fs::read_to_string(project.path().join(".env.example")).unwrap();
        let env = fs::read_to_string(project.path().join(".env")).unwrap();
        assert_eq!(
            example,
            "# OpenAI API Key\nOPENAI_API_KEY=\"\"\n# 调用的模型名\nOPENAI_MODEL=\"\"\n\n# Fake server（服务器）\n# SSH 登录密码\nSSH_PASSWORD=\"\"\nSSH_PORT=\"\"\n"
        );
        // The real file has the same comments and the values; the comments hold no value.
        assert!(env.contains("# Fake server（服务器）\n# SSH 登录密码\nSSH_PASSWORD=\""));
        let comments: String = env.lines().filter(|l| l.starts_with('#')).collect();
        assert!(!comments.contains(FAKE_KEY) && !comments.contains(FAKE_PASSWORD));
        assert!(!example.contains(FAKE_KEY) && !example.contains(FAKE_PASSWORD));
    }

    #[test]
    fn stale_preview_cannot_overwrite_external_edits_or_change_the_selection() {
        let data = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let vault = vault(data.path());
        let key = api_key(&vault);
        let mut export = request(project.path(), vec![selection(&key, None)], &[]);
        let revision = preview(&vault, &export).unwrap().revision;
        export.skip_keys.push("OPENAI_MODEL".into());
        assert!(apply_checked(&vault, &export, &revision).is_err());
        export.skip_keys.clear();
        let path = project.path().join(".env");
        fs::write(&path, "OPENAI_API_KEY=external-edit\n").unwrap();
        assert!(apply_checked(&vault, &export, &revision).is_err());
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "OPENAI_API_KEY=external-edit\n"
        );
        assert!(!project.path().join(".env.example").exists());
        assert!(!project.path().join(".gitignore").exists());
        apply(&vault, &export).unwrap();
        assert!(fs::read_to_string(path).unwrap().contains(FAKE_KEY));
    }

    #[test]
    fn preview_does_not_decrypt_but_apply_rejects_corrupt_payloads() {
        let data = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let vault = vault(data.path());
        let database = Database::open(data.path().join("vault.sqlite")).unwrap();
        let id = database
            .create_secret(secrethub_storage::NewSecret {
                name: "Corrupt fixture".into(),
                provider_id: "generic".into(),
                env_key: "TEST_KEY".into(),
                description: String::new(),
                tags: Vec::new(),
                ciphertext: vec![0],
                nonce: vec![0; 12],
            })
            .unwrap();
        let export = request(project.path(), vec![selection(&id, None)], &[]);
        assert_eq!(preview(&vault, &export).unwrap().rows[0].display, MASK);
        assert!(apply(&vault, &export).is_err());
        assert!(!project.path().join(".env").exists());
    }

    #[test]
    fn preview_masks_secrets_shows_plain_values_and_names_the_source() {
        let data = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let vault = vault(data.path());
        let key = api_key(&vault);
        let server = group(&vault, "Fake server", "203.0.113.7");
        let preview = preview(
            &vault,
            &request(
                project.path(),
                vec![
                    selection(&key, None),
                    selection(&server, Some(&["SSH_HOST", "SSH_PASSWORD"])),
                ],
                &[],
            ),
        )
        .unwrap();
        let shown: Vec<_> = preview
            .rows
            .iter()
            .map(|r| {
                (
                    r.key.as_str(),
                    r.source_name.as_str(),
                    r.display.as_str(),
                    r.secret,
                )
            })
            .collect();
        assert_eq!(
            shown,
            [
                ("OPENAI_API_KEY", "Fake OpenAI", MASK, true),
                ("OPENAI_MODEL", "Fake OpenAI", "fake-model", false),
                ("SSH_HOST", "Fake server", "203.0.113.7", false),
                ("SSH_PASSWORD", "Fake server", MASK, true),
            ]
        );
        assert!(statuses(&preview)
            .iter()
            .all(|(_, status)| *status == "new"));
        let text = serde_json::to_string(&preview).unwrap();
        assert!(!text.contains(FAKE_KEY) && !text.contains(FAKE_PASSWORD));
    }

    #[test]
    fn preview_flags_overwrites_and_internal_conflicts_and_skip_clears_them() {
        let data = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let vault = vault(data.path());
        let first = group(&vault, "Server A", "203.0.113.7");
        let second = group(&vault, "Server B", "198.51.100.9");
        fs::write(project.path().join(".env"), "KEEP=1\nSSH_PORT=2222\n").unwrap();

        // Two groups both produce SSH_HOST: both rows are conflicts; SSH_PORT already exists.
        let clash = request(
            project.path(),
            vec![
                selection(&first, Some(&["SSH_HOST", "SSH_PORT"])),
                selection(&second, Some(&["SSH_HOST"])),
            ],
            &[],
        );
        let result = preview(&vault, &clash).unwrap();
        assert_eq!(
            statuses(&result),
            [
                ("SSH_HOST", "conflict"),
                ("SSH_PORT", "overwrite"),
                ("SSH_HOST", "conflict")
            ]
        );
        assert!(apply(&vault, &clash).is_err());
        assert!(!fs::read_to_string(project.path().join(".env"))
            .unwrap()
            .contains("SSH_HOST"));

        // Cancelling one of them (a narrower subset) makes the export possible.
        let fixed = request(
            project.path(),
            vec![
                selection(&first, Some(&["SSH_HOST", "SSH_PORT"])),
                selection(&second, Some(&["SSH_PASSWORD"])),
            ],
            &[],
        );
        assert_eq!(
            statuses(&preview(&vault, &fixed).unwrap()),
            [
                ("SSH_HOST", "new"),
                ("SSH_PORT", "overwrite"),
                ("SSH_PASSWORD", "new")
            ]
        );
    }

    #[test]
    fn apply_merges_skips_keys_records_the_project_and_protects_gitignore() {
        let data = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let vault = vault(data.path());
        let key = api_key(&vault);
        let server = group(&vault, "Fake server", "203.0.113.7");
        fs::write(
            project.path().join(".env"),
            "KEEP=1\nSSH_PORT=2222\nOPENAI_MODEL=old\n",
        )
        .unwrap();

        let outcome = apply(
            &vault,
            &request(
                project.path(),
                vec![selection(&key, None), selection(&server, None)],
                &["SSH_PORT", "OPENAI_MODEL"],
            ),
        )
        .unwrap();
        assert_eq!(outcome.skipped, ["OPENAI_MODEL", "SSH_PORT"]);
        assert_eq!(
            outcome.written,
            ["OPENAI_API_KEY", "SSH_HOST", "SSH_PASSWORD"]
        );
        let env = fs::read_to_string(project.path().join(".env")).unwrap();
        assert!(
            env.contains("KEEP=1")
                && env.contains("SSH_PORT=2222")
                && env.contains("OPENAI_MODEL=old")
        );
        assert!(env.contains(&format!("OPENAI_API_KEY=\"{FAKE_KEY}\"")));
        assert!(env.contains(&format!("SSH_PASSWORD=\"{FAKE_PASSWORD}\"")));
        assert!(env.contains("SSH_HOST=\"203.0.113.7\""));
        let example = fs::read_to_string(project.path().join(".env.example")).unwrap();
        assert!(!example.contains(FAKE_KEY) && !example.contains(FAKE_PASSWORD));
        assert!(fs::read_to_string(project.path().join(".gitignore"))
            .unwrap()
            .contains(".env"));
        let projects = vault.list_projects().unwrap();
        assert_eq!(projects.len(), 1);
        assert!(vault
            .list_audit()
            .unwrap()
            .iter()
            .any(|event| event.operation == "env_exported"
                && event.secret_id.as_deref() == Some(server.as_str())));
        let audit = serde_json::to_string(&vault.list_audit().unwrap()).unwrap();
        assert!(!audit.contains(FAKE_KEY) && !audit.contains(FAKE_PASSWORD));
    }

    #[test]
    fn selections_are_validated() {
        let data = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let vault = vault(data.path());
        let key = api_key(&vault);
        let server = group(&vault, "Fake server", "203.0.113.7");
        let personal = vault
            .create_item(secrethub_core::NewItem {
                item_type: "bank_card".into(),
                name: "Fake card".into(),
                fields: [("bank", "Fake Bank"), ("card_number", "4111111111111111")]
                    .into_iter()
                    .map(|(k, v)| (k.to_owned(), v.to_owned()))
                    .collect(),
                tags: Vec::new(),
                favorite: false,
                dev_use: false,
                env_key: String::new(),
            })
            .unwrap();
        let attempt = |selections| preview(&vault, &request(project.path(), selections, &[]));
        assert!(attempt(Vec::new()).is_err());
        assert!(attempt(vec![selection(&personal, None)]).is_err());
        assert!(attempt(vec![selection("missing", None)]).is_err());
        assert!(attempt(vec![selection(&key, Some(&["X"]))]).is_err());
        assert!(attempt(vec![selection(&server, Some(&["NOPE"]))]).is_err());
        assert!(attempt(vec![selection(&key, None), selection(&server, Some(&[]))]).is_err());
        assert!(attempt(vec![selection(&server, Some(&["SSH_PORT", "SSH_PORT"]))]).is_err());
        assert!(attempt(vec![selection(&server, None), selection(&server, None)]).is_err());
        let missing = tempfile::tempdir().unwrap().path().join("gone");
        assert!(preview(&vault, &request(&missing, vec![selection(&key, None)], &[])).is_err());
        assert!(apply(
            &vault,
            &request(
                project.path(),
                vec![selection(&key, None)],
                &["OPENAI_API_KEY", "OPENAI_MODEL"]
            )
        )
        .is_err());
    }

    #[test]
    fn invalid_existing_env_fails_without_leaking_parse_input_or_writing_files() {
        let data = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let vault = vault(data.path());
        let key = api_key(&vault);
        let invalid_env = "BROKEN=\"parse-secret-sentinel";
        let env_path = project.path().join(".env");
        fs::write(&env_path, invalid_env).unwrap();

        let error = apply(
            &vault,
            &request(project.path(), vec![selection(&key, None)], &[]),
        )
        .unwrap_err();

        assert_eq!(
            error,
            "existing .env could not be parsed; fix its syntax first"
        );
        assert!(!error.contains("parse-secret-sentinel"));
        assert_eq!(fs::read_to_string(env_path).unwrap(), invalid_env);
        assert!(!project.path().join(".env.example").exists());
        assert!(!project.path().join(".gitignore").exists());
    }

    #[test]
    fn requests_use_camel_case_names() {
        let request: ExportRequestV2 = serde_json::from_str(
            r#"{"directory":"C:/p","selections":[{"secretId":"a"},{"secretId":"g","variables":["X"]}],"skipKeys":["K"]}"#,
        )
        .unwrap();
        assert_eq!(
            request.selections[1].variables.as_deref(),
            Some(&["X".to_owned()][..])
        );
        assert_eq!(request.skip_keys, ["K"]);
    }
}
