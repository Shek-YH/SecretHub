//! Safe dotenv preview and atomic export.

use std::{
    collections::HashSet,
    fs,
    io::{Cursor, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvEntry {
    pub key: String,
    pub value: String,
    pub comment: Option<String>,
    pub separator_before: bool,
}

impl EnvEntry {
    pub fn new(key: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            value: value.into(),
            comment: None,
            separator_before: false,
        }
    }

    pub fn with_comment(
        key: impl Into<String>,
        value: impl Into<String>,
        comment: impl Into<String>,
    ) -> Self {
        Self {
            key: key.into(),
            value: value.into(),
            comment: Some(comment.into()),
            separator_before: false,
        }
    }

    pub fn with_separator_before(mut self) -> Self {
        self.separator_before = true;
        self
    }
}

#[derive(Debug, Error)]
pub enum ExportError {
    #[error("invalid environment variable key: {0}")]
    InvalidKey(String),
    #[error("dotenv parse failed: {0}")]
    Parse(#[from] dotenvy::Error),
    #[error("invalid import JSON: {0}")]
    InvalidJson(String),
    #[error("filesystem error: {0}")]
    Io(#[from] std::io::Error),
}

pub fn render_env(entries: &[EnvEntry]) -> Result<String, ExportError> {
    let mut output = String::new();
    for entry in entries {
        validate_key(&entry.key)?;
        if entry.separator_before && !output.is_empty() && !output.ends_with("\n\n") {
            output.push('\n');
        }
        if let Some(comment) = &entry.comment {
            for line in comment.lines() {
                output.push_str("# ");
                output.push_str(line.trim());
                output.push('\n');
            }
        }
        output.push_str(&entry.key);
        output.push_str("=\"");
        output.push_str(&escape_value(&entry.value));
        output.push_str("\"\n");
    }
    Ok(output)
}

pub fn render_example(entries: &[EnvEntry]) -> Result<String, ExportError> {
    render_env(
        &entries
            .iter()
            .map(|entry| {
                let mut example = EnvEntry::new(&entry.key, "");
                example.comment = entry.comment.clone();
                example.separator_before = entry.separator_before;
                example
            })
            .collect::<Vec<_>>(),
    )
}

pub fn parse_env_entries(contents: &str) -> Result<Vec<EnvEntry>, ExportError> {
    dotenvy::from_read_iter(Cursor::new(contents.as_bytes()))
        .map(|item| {
            let (key, value) = item?;
            validate_key(&key)?;
            Ok(EnvEntry::new(key, value))
        })
        .collect()
}

pub fn parse_json_entries(contents: &str) -> Result<Vec<EnvEntry>, ExportError> {
    let value: serde_json::Value = serde_json::from_str(contents)
        .map_err(|error| ExportError::InvalidJson(error.to_string()))?;
    let object = value
        .as_object()
        .ok_or_else(|| ExportError::InvalidJson("import JSON must be an object".to_owned()))?;
    object
        .iter()
        .map(|(key, value)| {
            validate_key(key)?;
            let value = value
                .as_str()
                .map(ToOwned::to_owned)
                .or_else(|| value.as_number().map(ToString::to_string))
                .or_else(|| value.as_bool().map(|value| value.to_string()))
                .ok_or_else(|| {
                    ExportError::InvalidJson(format!(
                        "JSON value for {key} must be a string, number or boolean"
                    ))
                })?;
            Ok(EnvEntry::new(key, value))
        })
        .collect()
}

pub fn detect_conflicts(existing: &str, desired: &[EnvEntry]) -> Result<Vec<String>, ExportError> {
    let existing_keys: HashSet<String> = dotenvy::from_read_iter(Cursor::new(existing.as_bytes()))
        .map(|item| item.map(|(key, _)| key))
        .collect::<Result<_, _>>()?;
    Ok(desired
        .iter()
        .filter(|entry| existing_keys.contains(&entry.key))
        .map(|entry| entry.key.clone())
        .collect())
}

/// Upserts `entries` into an existing dotenv file. Unrelated lines, comments and
/// ordering are kept; planned keys are replaced in place and new keys appended.
pub fn merge_env(existing: &str, entries: &[EnvEntry]) -> Result<String, ExportError> {
    let (existing, crlf) = normalize_newlines(existing);
    parse_env_entries(&existing)?;
    let mut output = String::new();
    let mut written = HashSet::new();
    let mut lines = existing.lines();
    while let Some(line) = lines.next() {
        let key = assignment_key(line);
        let mut block = format!("{line}\n");
        if let Some(quote) = open_quote(line) {
            for next in lines.by_ref() {
                block.push_str(next);
                block.push('\n');
                if find_unescaped(next, quote).is_some() {
                    break;
                }
            }
        }
        match key.and_then(|key| entries.iter().find(|entry| entry.key == key)) {
            Some(entry) => {
                if written.insert(entry.key.clone()) {
                    output.push_str(&render_env(&[EnvEntry::new(&entry.key, &entry.value)])?);
                }
            }
            None => output.push_str(&block),
        }
    }
    let missing = entries
        .iter()
        .filter(|entry| !written.contains(&entry.key))
        .cloned()
        .collect::<Vec<_>>();
    append_rendered(&mut output, &render_env(&missing)?);
    Ok(restore_newlines(output, crlf))
}

/// Appends empty example lines for keys the existing `.env.example` lacks.
pub fn merge_example(existing: &str, entries: &[EnvEntry]) -> Result<String, ExportError> {
    let (existing, crlf) = normalize_newlines(existing);
    let present = parse_env_entries(&existing)?
        .into_iter()
        .map(|entry| entry.key)
        .collect::<HashSet<_>>();
    let missing = entries
        .iter()
        .filter(|entry| !present.contains(&entry.key))
        .cloned()
        .collect::<Vec<_>>();
    let mut output = existing;
    if !output.is_empty() && !output.ends_with('\n') {
        output.push('\n');
    }
    append_rendered(&mut output, &render_example(&missing)?);
    Ok(restore_newlines(output, crlf))
}

fn normalize_newlines(text: &str) -> (String, bool) {
    (text.replace("\r\n", "\n"), text.contains("\r\n"))
}

fn restore_newlines(text: String, crlf: bool) -> String {
    if crlf {
        text.replace('\n', "\r\n")
    } else {
        text
    }
}

fn append_rendered(output: &mut String, rendered: &str) {
    if rendered.is_empty() {
        return;
    }
    if !output.is_empty() && !output.ends_with("\n\n") {
        output.push('\n');
    }
    output.push_str(rendered);
}

fn assignment_key(line: &str) -> Option<&str> {
    let line = line.trim_start();
    let line = line.strip_prefix("export ").unwrap_or(line);
    let (key, _) = line.split_once('=')?;
    let key = key.trim();
    validate_key(key).ok().map(|_| key)
}

/// Returns the quote character when the line's value opens a quoted string
/// that continues on following lines.
fn open_quote(line: &str) -> Option<char> {
    assignment_key(line)?;
    let (_, value) = line.split_once('=')?;
    let value = value.trim_start();
    let quote = value.chars().next().filter(|ch| matches!(ch, '"' | '\''))?;
    find_unescaped(&value[1..], quote)
        .is_none()
        .then_some(quote)
}

fn find_unescaped(text: &str, quote: char) -> Option<usize> {
    let mut escaped = false;
    for (index, ch) in text.char_indices() {
        if escaped {
            escaped = false;
        } else if ch == '\\' && quote == '"' {
            escaped = true;
        } else if ch == quote {
            return Some(index);
        }
    }
    None
}

pub fn validate_export_directory(path: &Path) -> Result<PathBuf, ExportError> {
    let canonical = fs::canonicalize(path)?;
    if !canonical.is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "export target is not a directory",
        )
        .into());
    }
    Ok(canonical)
}

pub fn write_atomic(
    path: &Path,
    contents: &str,
    replace_existing: bool,
) -> Result<(), ExportError> {
    if !replace_existing && fs::symlink_metadata(path).is_ok() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "target exists; explicit replacement required",
        )
        .into());
    }
    let (temp_path, mut file) = create_atomic_temp(path)?;
    let write_result = file
        .write_all(contents.as_bytes())
        .and_then(|()| file.sync_all());
    drop(file);
    let result = write_result.and_then(|()| {
        if replace_existing {
            fs::rename(&temp_path, path)?;
        } else {
            fs::hard_link(&temp_path, path)?;
        }
        Ok(())
    });
    let _ = fs::remove_file(&temp_path);
    result?;
    Ok(())
}

static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

fn create_atomic_temp(path: &Path) -> Result<(PathBuf, fs::File), ExportError> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let file_name = path.file_name().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "target has no file name")
    })?;
    loop {
        let counter = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let mut temp_name = file_name.to_os_string();
        temp_name.push(format!(".{}.{}.tmp", std::process::id(), counter));
        let temp_path = parent.join(temp_name);
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;

            options.mode(0o600);
        }
        match options.open(&temp_path) {
            Ok(file) => return Ok((temp_path, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        }
    }
}

fn read_gitignore(path: &Path) -> Result<Option<String>, ExportError> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
        Ok(metadata) if metadata.is_file() => Ok(Some(fs::read_to_string(path)?)),
        Ok(_) => Err(std::io::Error::other("expected a regular .gitignore file").into()),
    }
}

pub fn gitignore_has_env(path: &Path) -> Result<bool, ExportError> {
    let Some(contents) = read_gitignore(path)? else {
        return Ok(false);
    };
    let directory = path.parent().unwrap_or_else(|| Path::new("."));
    if has_git_metadata(directory)? {
        let status = std::process::Command::new("git")
            .args(["check-ignore", "--no-index", "--quiet", "--", ".env"])
            .current_dir(directory)
            .output()?
            .status;
        if status.success() {
            return Ok(true);
        }
        if status.code() == Some(1) {
            return Ok(false);
        }
        return Err(std::io::Error::other(format!(
            "git check-ignore failed with status {}",
            status
        ))
        .into());
    }
    let mut ignored = false;
    for line in contents.lines().map(str::trim_end) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('!') {
            ignored = false;
        } else if matches!(line, ".env" | "/.env" | "**/.env" | "*.env" | "*") {
            ignored = true;
        }
    }
    Ok(ignored)
}

pub fn ensure_gitignore_env(path: &Path) -> Result<bool, ExportError> {
    if gitignore_has_env(path)? {
        return Ok(false);
    }
    let original = read_gitignore(path)?;
    let previous = original.as_deref().unwrap_or_default();
    let separator = if previous.is_empty() || previous.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    if read_gitignore(path)? != original {
        return Err(std::io::Error::other(".gitignore changed during export").into());
    }
    write_atomic(
        path,
        &format!("{}{}.env\n", previous, separator),
        original.is_some(),
    )?;
    if !gitignore_has_env(path)? {
        return Err(std::io::Error::other(".env is not ignored after updating .gitignore").into());
    }
    Ok(true)
}

pub fn env_is_tracked(directory: &Path) -> Result<bool, ExportError> {
    if !has_git_metadata(directory)? {
        return Ok(false);
    }
    let status = std::process::Command::new("git")
        .args(["ls-files", "--cached", "-z", "--", ".env"])
        .current_dir(directory)
        .output()?;
    if status.status.success() {
        return Ok(!status.stdout.is_empty());
    }
    Err(std::io::Error::other(format!(
        "git ls-files failed: {}",
        String::from_utf8_lossy(&status.stderr).trim()
    ))
    .into())
}

fn has_git_metadata(directory: &Path) -> Result<bool, std::io::Error> {
    for ancestor in directory.ancestors() {
        match fs::symlink_metadata(ancestor.join(".git")) {
            Ok(_) => return Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(false)
}

fn validate_key(key: &str) -> Result<(), ExportError> {
    let mut chars = key.chars();
    let valid = matches!(chars.next(), Some('_' | 'A'..='Z' | 'a'..='z'))
        && chars.all(|ch| ch == '_' || ch.is_ascii_alphanumeric());
    if valid {
        Ok(())
    } else {
        Err(ExportError::InvalidKey(key.to_owned()))
    }
}

fn escape_value(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        // Keep `$` literal so dotenv readers do not expand it as a variable.
        .replace('$', "\\$")
        .replace('\r', "\\r")
        .replace('\n', "\\n")
        .replace('\t', "\\t")
}
