use secrethub_exporter::{
    detect_conflicts, ensure_gitignore_env, env_is_tracked, gitignore_has_env, merge_env,
    merge_example, parse_env_entries, parse_json_entries, render_env, render_example, write_atomic,
    EnvEntry,
};

#[test]
fn writes_values_with_spaces_hash_quotes_json_unicode_and_multiline_safely() {
    let entries = vec![
        EnvEntry::new("OPENAI_API_KEY", "fixture value #1"),
        EnvEntry::new("JSON_CONFIG", r#"{"mode":"local"}"#),
        EnvEntry::new("PRIVATE_KEY", "line one\nline two"),
        EnvEntry::new("UNICODE_LABEL", "你好 SecretHub"),
    ];
    let rendered = render_env(&entries).unwrap();

    assert!(rendered.contains("OPENAI_API_KEY=\"fixture value #1\""));
    assert!(rendered.contains("JSON_CONFIG=\"{\\\"mode\\\":\\\"local\\\"}\""));
    assert!(rendered.contains("PRIVATE_KEY=\"line one\\nline two\""));
    assert!(rendered.contains("UNICODE_LABEL=\"你好 SecretHub\""));
    assert!(!rendered.contains("OPENAI_API_KEY=fixture value #1"));
}

#[test]
fn renders_example_without_secret_values_and_reports_existing_key_conflicts() {
    let entries = vec![EnvEntry::new("OPENAI_API_KEY", "fixture value")];
    assert_eq!(render_example(&entries).unwrap(), "OPENAI_API_KEY=\"\"\n");

    let conflicts = detect_conflicts("OPENAI_API_KEY=old\nOTHER=value\n", &entries).unwrap();
    assert_eq!(conflicts, vec!["OPENAI_API_KEY"]);
}

#[test]
fn renders_notes_as_comments_without_exporting_secret_hub_metadata() {
    let entries = vec![EnvEntry::with_comment(
        "DEEPSEEK_API_KEY",
        "fixture-value",
        "local development only",
    )];
    let rendered = render_env(&entries).unwrap();
    assert_eq!(
        rendered,
        "# local development only\nDEEPSEEK_API_KEY=\"fixture-value\"\n"
    );
    assert!(!rendered.contains("value_type"));
    assert!(!rendered.contains("DEEPSEEK-V4.1-FLASH"));
}

#[test]
fn separates_each_credential_group_with_a_blank_line() {
    let rendered = render_env(&[
        EnvEntry::new("OPENAI_API_KEY", "fixture-openai"),
        EnvEntry::new("DEEPSEEK_API_KEY", "fixture-deepseek").with_separator_before(),
    ])
    .unwrap();
    assert_eq!(
        rendered,
        "OPENAI_API_KEY=\"fixture-openai\"\n\nDEEPSEEK_API_KEY=\"fixture-deepseek\"\n"
    );
}

#[test]
fn checks_and_explicitly_repairs_gitignore_without_touching_existing_rules() {
    let directory = tempfile::tempdir().unwrap();
    let gitignore = directory.path().join(".gitignore");
    assert!(!gitignore_has_env(&gitignore).unwrap());
    assert!(ensure_gitignore_env(&gitignore).unwrap());
    assert!(gitignore_has_env(&gitignore).unwrap());
    assert!(!ensure_gitignore_env(&gitignore).unwrap());
    assert_eq!(std::fs::read_to_string(gitignore).unwrap(), ".env\n");
}

#[test]
fn gitignore_check_does_not_confuse_env_suffixes_or_ignore_later_negation() {
    let directory = tempfile::tempdir().unwrap();
    let gitignore = directory.path().join(".gitignore");

    std::fs::write(&gitignore, ".env.*\n").unwrap();
    assert!(!gitignore_has_env(&gitignore).unwrap());

    std::fs::write(&gitignore, ".env\n!.env\n").unwrap();
    assert!(!gitignore_has_env(&gitignore).unwrap());

    std::fs::write(&gitignore, ".env.*\n.env\n").unwrap();
    assert!(gitignore_has_env(&gitignore).unwrap());
}

#[test]
fn gitignore_repair_does_not_follow_links_or_trust_uncertain_rules() {
    let directory = tempfile::tempdir().unwrap();
    let gitignore = directory.path().join(".gitignore");
    let target = directory.path().join("other");
    std::fs::write(&target, "original\n").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&target, &gitignore).unwrap();
    #[cfg(windows)]
    if std::os::windows::fs::symlink_file(&target, &gitignore).is_err() {
        std::fs::create_dir(&gitignore).unwrap();
    }
    assert!(ensure_gitignore_env(&gitignore).is_err());
    assert_eq!(std::fs::read_to_string(target).unwrap(), "original\n");
    let rules = directory.path().join("rules");
    for contents in [" .env\n", ".env\n!.e?v\n"] {
        std::fs::write(&rules, contents).unwrap();
        assert!(ensure_gitignore_env(&rules).unwrap());
        assert!(gitignore_has_env(&rules).unwrap());
    }
}

#[test]
fn gitignore_check_uses_effective_rules_inside_a_repository() {
    let directory = tempfile::tempdir().unwrap();
    let initialize = std::process::Command::new("git")
        .args(["init", "--quiet"])
        .current_dir(directory.path())
        .status()
        .unwrap();
    assert!(initialize.success());
    let gitignore = directory.path().join(".gitignore");

    std::fs::write(&gitignore, ".env.*\n").unwrap();
    assert!(!gitignore_has_env(&gitignore).unwrap());

    std::fs::write(&gitignore, ".env\n!.env\n").unwrap();
    assert!(!gitignore_has_env(&gitignore).unwrap());

    std::fs::write(&gitignore, "*.local\n.env\n").unwrap();
    assert!(gitignore_has_env(&gitignore).unwrap());
}

#[test]
fn previews_env_and_json_imports_without_persisting_values() {
    let env_entries = parse_env_entries("OPENAI_API_KEY=fixture\nPORT=3000\n").unwrap();
    assert_eq!(
        env_entries
            .iter()
            .map(|entry| entry.key.as_str())
            .collect::<Vec<_>>(),
        vec!["OPENAI_API_KEY", "PORT"]
    );
    let json_entries =
        parse_json_entries(r#"{"SUPABASE_URL":"https://example.invalid","DEBUG":true}"#).unwrap();
    assert_eq!(
        json_entries
            .iter()
            .find(|entry| entry.key == "SUPABASE_URL")
            .unwrap()
            .value,
        "https://example.invalid"
    );
    assert_eq!(
        json_entries
            .iter()
            .find(|entry| entry.key == "DEBUG")
            .unwrap()
            .value,
        "true"
    );
    assert!(parse_json_entries(r#"["not-an-object"]"#).is_err());
}

#[test]
fn merges_into_existing_env_keeping_unrelated_lines_and_replacing_planned_keys() {
    let existing = "# app settings
PORT=3000
export OPENAI_API_KEY=old
CERT=\"line one
OPENAI_MODEL=not-a-key\"
OPENAI_API_KEY=duplicate
";
    let entries = vec![
        EnvEntry::new("OPENAI_API_KEY", "fixture value"),
        EnvEntry::new("OPENAI_MODEL", "gpt-fixture"),
    ];

    let merged = merge_env(existing, &entries).unwrap();

    assert_eq!(
        merged,
        "# app settings
PORT=3000
OPENAI_API_KEY=\"fixture value\"
CERT=\"line one
OPENAI_MODEL=not-a-key\"

OPENAI_MODEL=\"gpt-fixture\"
"
    );
    let parsed = parse_env_entries(&merged).unwrap();
    assert!(parsed.contains(&EnvEntry::new("PORT", "3000")));
    assert!(parsed.contains(&EnvEntry::new("OPENAI_API_KEY", "fixture value")));
    assert!(parsed.contains(&EnvEntry::new(
        "CERT",
        "line one
OPENAI_MODEL=not-a-key"
    )));
}

#[test]
fn merge_into_missing_env_matches_a_fresh_render_and_rejects_malformed_files() {
    let entries = vec![EnvEntry::new("OPENAI_API_KEY", "fixture value")];
    assert_eq!(
        merge_env("", &entries).unwrap(),
        render_env(&entries).unwrap()
    );
    assert!(merge_env(
        "NOT A DOTENV LINE
",
        &entries
    )
    .is_err());
}

#[test]
fn merges_example_by_appending_only_missing_keys() {
    let entries = vec![
        EnvEntry::new("OPENAI_API_KEY", "fixture value"),
        EnvEntry::new("OPENAI_MODEL", "gpt-fixture"),
    ];
    let merged = merge_example(
        "OPENAI_API_KEY=your-key-here
",
        &entries,
    )
    .unwrap();
    assert_eq!(
        merged,
        "OPENAI_API_KEY=your-key-here

OPENAI_MODEL=\"\"
"
    );
    assert!(!merged.contains("fixture value"));
    assert_eq!(
        merge_example(
            "OPENAI_API_KEY=
",
            &entries
        )
        .unwrap(),
        "OPENAI_API_KEY=

OPENAI_MODEL=\"\"
"
    );
}

#[test]
fn atomic_write_replaces_existing_file_and_rejects_overwrite_when_disabled() {
    let directory = tempfile::tempdir().unwrap();
    let target = directory.path().join(".env");
    std::fs::write(&target, "ORIGINAL=value\n").unwrap();

    assert!(write_atomic(&target, "UPDATED=value\n", false).is_err());
    assert_eq!(
        std::fs::read_to_string(&target).unwrap(),
        "ORIGINAL=value\n"
    );

    write_atomic(&target, "UPDATED=value\n", true).unwrap();
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "UPDATED=value\n");
}

#[cfg(unix)]
#[test]
fn atomic_write_creates_env_with_private_permissions() {
    use std::os::unix::fs::PermissionsExt;

    let directory = tempfile::tempdir().unwrap();
    let target = directory.path().join(".env");
    write_atomic(&target, "VALUE=fixture\n", false).unwrap();

    assert_eq!(
        std::fs::metadata(target).unwrap().permissions().mode() & 0o777,
        0o600
    );
}

#[test]
fn failed_atomic_replacement_keeps_existing_target_and_cleans_temporary_file() {
    let directory = tempfile::tempdir().unwrap();
    let target = directory.path().join(".env");
    std::fs::create_dir(&target).unwrap();
    let sentinel = target.join("sentinel");
    std::fs::write(&sentinel, "preserved").unwrap();

    assert!(write_atomic(&target, "replacement", true).is_err());
    assert_eq!(std::fs::read_to_string(sentinel).unwrap(), "preserved");
    assert_eq!(
        std::fs::read_dir(directory.path()).unwrap().count(),
        1,
        "failed replacement should remove its unique temporary file"
    );
}

#[test]
fn concurrent_no_overwrite_writes_use_isolated_temporary_files() {
    let directory = tempfile::tempdir().unwrap();
    let target = directory.path().join(".env");
    let workers = (0..12)
        .map(|index| {
            let target = target.clone();
            std::thread::spawn(move || {
                write_atomic(&target, &format!("VALUE={index}\n"), false).is_ok()
            })
        })
        .collect::<Vec<_>>();
    let successes = workers
        .into_iter()
        .map(|worker| worker.join().unwrap())
        .filter(|success| *success)
        .count();

    assert_eq!(successes, 1);
    assert!(std::fs::read_to_string(&target)
        .unwrap()
        .starts_with("VALUE="));
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
}

#[test]
fn git_tracking_check_handles_non_repository_and_reports_repository_errors() {
    let directory = tempfile::tempdir().unwrap();
    assert!(!env_is_tracked(directory.path()).unwrap());

    let git_directory = directory.path().join(".git");
    std::fs::create_dir(&git_directory).unwrap();
    assert!(env_is_tracked(directory.path()).is_err());
}

#[test]
fn git_tracking_check_distinguishes_tracked_and_untracked_env_files() {
    let directory = tempfile::tempdir().unwrap();
    let initialize = std::process::Command::new("git")
        .args(["init", "--quiet"])
        .current_dir(directory.path())
        .status()
        .unwrap();
    assert!(initialize.success());

    assert!(!env_is_tracked(directory.path()).unwrap());
    let env_file = directory.path().join(".env");
    std::fs::write(&env_file, "VALUE=fixture\n").unwrap();
    assert!(!env_is_tracked(directory.path()).unwrap());

    let add = std::process::Command::new("git")
        .args(["add", ".env"])
        .current_dir(directory.path())
        .status()
        .unwrap();
    assert!(add.success());
    assert!(env_is_tracked(directory.path()).unwrap());
}
