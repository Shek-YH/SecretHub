//! One-click "connect AI tools": registers the bundled MCP sidecar with Claude Code, Claude Desktop
//! and Cursor, and copies the bundled skills into the user's Claude skills directory.
//! Nothing here touches the vault or any secret. The filesystem logic takes explicit paths so it can
//! be tested against temp directories.

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};
use tauri::{AppHandle, Manager};

use crate::platform;

pub const SKILL_NAMES: [&str; 6] = [
    "secrethub-project-env",
    "secrethub-import",
    "secrethub-model-refresh",
    "secrethub-key-onboarding",
    "secrethub-catalog-maintainer",
    "secrethub-secure-input",
];
const SERVER_NAME: &str = "secrethub";
const STATE_FILE: &str = "ai-connect.json";

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ConnectItem {
    pub id: String,
    /// "connected" | "skipped" | "failed"
    pub status: String,
    pub detail: String,
}

impl ConnectItem {
    fn new(id: &str, status: &str, detail: impl Into<String>) -> Self {
        Self {
            id: id.to_owned(),
            status: status.to_owned(),
            detail: detail.into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct ConnectState {
    connected_version: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectStatus {
    pub connected_version: Option<String>,
    pub app_version: String,
    pub sidecar_found: bool,
}

// ---------- path helpers ----------

/// Installed layout: the sidecar sits next to the main exe. Dev builds fall back to `binaries/`.
fn locate_sidecar() -> Option<PathBuf> {
    let exe = env::current_exe().ok()?;
    let beside = exe.parent()?.join(platform::SIDECAR_FILE);
    if beside.is_file() {
        return Some(beside);
    }
    if cfg!(debug_assertions) {
        let dev = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("binaries")
            .join(platform::dev_sidecar_file());
        if dev.is_file() {
            return Some(dev);
        }
    }
    None
}

fn locate_skills(app: &AppHandle) -> Option<PathBuf> {
    if let Ok(resources) = app.path().resource_dir() {
        let bundled = resources.join("skills");
        if bundled.is_dir() {
            return Some(bundled);
        }
    }
    if cfg!(debug_assertions) {
        let dev = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../skills");
        if dev.is_dir() {
            return Some(dev);
        }
    }
    None
}

fn find_in_path(
    name: &str,
    path_var: Option<std::ffi::OsString>,
    exts: &[&str],
) -> Option<PathBuf> {
    let path_var = path_var?;
    for dir in env::split_paths(&path_var) {
        for ext in exts {
            let candidate = dir.join(format!("{name}{ext}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn find_claude() -> Option<PathBuf> {
    find_in_path(
        "claude",
        platform::tool_search_path(),
        platform::EXECUTABLE_EXTS,
    )
}

// ---------- JSON config merge ----------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectItemResult {
    Connected(String),
    Skipped(String),
    Failed(String),
}

impl ConnectItemResult {
    fn into_item(self, id: &str) -> ConnectItem {
        match self {
            Self::Connected(detail) => ConnectItem::new(id, "connected", detail),
            Self::Skipped(detail) => ConnectItem::new(id, "skipped", detail),
            Self::Failed(detail) => ConnectItem::new(id, "failed", detail),
        }
    }
}

/// Merge `mcpServers.secrethub = {command, args: []}` into an MCP client config file.
/// Skipped when the parent directory does not exist (client not installed). An existing file is
/// backed up to `<file>.bak` first; unparsable JSON is never overwritten.
pub fn merge_mcp_json(file: &Path, exe: &Path) -> ConnectItemResult {
    let Some(parent) = file.parent() else {
        return ConnectItemResult::Skipped("配置路径无效".to_owned());
    };
    if !parent.is_dir() {
        return ConnectItemResult::Skipped("未检测到该软件（配置目录不存在）".to_owned());
    }
    let original = match fs::symlink_metadata(file) {
        Ok(metadata) if !metadata.is_file() => {
            return ConnectItemResult::Failed("配置路径不是普通文件，未做任何修改".into());
        }
        Ok(_) => match fs::read_to_string(file) {
            Ok(text) => Some(text),
            Err(error) => return ConnectItemResult::Failed(format!("无法读取配置文件：{error}")),
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return ConnectItemResult::Failed(format!("无法检查配置文件：{error}")),
    };
    let mut root: Value = if let Some(text) = &original {
        let text = text.trim_start_matches('\u{feff}');
        if text.trim().is_empty() {
            Value::Object(Map::new())
        } else {
            match serde_json::from_str(text) {
                Ok(value) => value,
                Err(error) => {
                    return ConnectItemResult::Failed(format!(
                        "配置文件不是有效的 JSON，未做任何修改：{error}"
                    ))
                }
            }
        }
    } else {
        Value::Object(Map::new())
    };
    let Some(object) = root.as_object_mut() else {
        return ConnectItemResult::Failed("配置文件顶层不是对象，未做任何修改".to_owned());
    };
    let servers = object
        .entry("mcpServers")
        .or_insert_with(|| Value::Object(Map::new()));
    let Some(servers) = servers.as_object_mut() else {
        return ConnectItemResult::Failed("mcpServers 不是对象，未做任何修改".to_owned());
    };
    let desired = json!({ "command": exe.to_string_lossy(), "args": [] });
    if let Some(existing) = servers.get(SERVER_NAME) {
        if existing == &desired {
            return ConnectItemResult::Connected(file.display().to_string());
        }
        return ConnectItemResult::Failed(
            "已有不同的 SecretHub 配置，已保留原文件，请确认后再连接".into(),
        );
    }
    servers.insert(SERVER_NAME.to_owned(), desired);
    if let Some(contents) = &original {
        let mut backup = file.as_os_str().to_owned();
        backup.push(".bak");
        if fs::symlink_metadata(&backup).is_ok() {
            backup.push(format!(".{}", uuid::Uuid::new_v4()));
        }
        if let Err(error) = secrethub_exporter::write_atomic(Path::new(&backup), contents, false) {
            return ConnectItemResult::Failed(format!("无法备份原配置：{error}"));
        }
        if fs::read_to_string(file).ok().as_ref() != Some(contents) {
            return ConnectItemResult::Failed("配置文件已变化，未覆盖，请重试".into());
        }
    }
    let text = match serde_json::to_string_pretty(&root) {
        Ok(text) => text,
        Err(error) => return ConnectItemResult::Failed(error.to_string()),
    };
    match secrethub_exporter::write_atomic(file, &text, original.is_some()) {
        Ok(()) => ConnectItemResult::Connected(file.display().to_string()),
        Err(error) => ConnectItemResult::Failed(format!("无法写入配置文件：{error}")),
    }
}

fn existing_claude_config_result(file: &Path, exe: &Path) -> Option<ConnectItemResult> {
    if !file.exists() {
        return None;
    }
    let text = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(error) => {
            return Some(ConnectItemResult::Failed(format!(
                "无法读取 Claude Code 配置：{error}"
            )))
        }
    };
    let root: Value = match serde_json::from_str(text.trim_start_matches('\u{feff}')) {
        Ok(value) => value,
        Err(error) => {
            return Some(ConnectItemResult::Failed(format!(
                "Claude Code 配置不是有效 JSON，已保留原文件：{error}"
            )))
        }
    };
    let Some(object) = root.as_object() else {
        return Some(ConnectItemResult::Failed(
            "Claude Code 配置顶层不是对象，已保留原文件".to_owned(),
        ));
    };
    let Some(servers) = object.get("mcpServers") else {
        return None;
    };
    let Some(servers) = servers.as_object() else {
        return Some(ConnectItemResult::Failed(
            "Claude Code 配置中的 mcpServers 不是对象，已保留原文件".to_owned(),
        ));
    };
    let Some(existing) = servers.get(SERVER_NAME) else {
        return None;
    };
    let matches_exe =
        existing.get("command").and_then(Value::as_str) == Some(exe.to_string_lossy().as_ref());
    let has_empty_args = existing
        .get("args")
        .and_then(Value::as_array)
        .is_some_and(Vec::is_empty);
    if matches_exe && has_empty_args {
        Some(ConnectItemResult::Connected(
            "Claude Code 已有同路径配置，未重复添加".to_owned(),
        ))
    } else {
        Some(ConnectItemResult::Failed(
            "Claude Code 已有同名但内容不同的配置，已保留原配置；请在 Settings > Connect AI tools 手动核对".to_owned(),
        ))
    }
}

// ---------- skills ----------

/// True for symlinks and, on Windows, junctions (any reparse point).
pub fn is_link(path: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    false
}

#[derive(Default)]
struct SkillCopySummary {
    copied_files: usize,
    conflicting_files: usize,
}

fn copy_dir_preserving_existing(from: &Path, to: &Path) -> std::io::Result<SkillCopySummary> {
    if is_link(to) {
        return Ok(SkillCopySummary {
            conflicting_files: 1,
            ..SkillCopySummary::default()
        });
    }
    fs::create_dir_all(to)?;
    let mut summary = SkillCopySummary::default();
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            let nested = copy_dir_preserving_existing(&entry.path(), &target)?;
            summary.copied_files += nested.copied_files;
            summary.conflicting_files += nested.conflicting_files;
        } else if is_link(&target) || is_link(&entry.path()) {
            summary.conflicting_files += 1;
        } else if !target.try_exists()? {
            let mut output = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&target)?;
            std::io::copy(&mut fs::File::open(entry.path())?, &mut output)?;
            summary.copied_files += 1;
        } else if fs::read(entry.path())? != fs::read(&target)? {
            summary.conflicting_files += 1;
        }
    }
    Ok(summary)
}

/// Add missing bundled skill files without replacing user files or links.
pub fn copy_skills(source_root: &Path, dest_root: &Path) -> Vec<ConnectItem> {
    SKILL_NAMES
        .iter()
        .map(|name| {
            let id = format!("skill:{name}");
            let source = source_root.join(name);
            let dest = dest_root.join(name);
            if !source.is_dir() {
                return ConnectItem::new(&id, "failed", "安装包里缺少该 skill");
            }
            if is_link(&dest) {
                return ConnectItem::new(&id, "skipped", "已链接开发目录");
            }
            let result = fs::create_dir_all(dest_root)
                .and_then(|()| copy_dir_preserving_existing(&source, &dest));
            match result {
                Ok(summary) if summary.conflicting_files > 0 => ConnectItem::new(
                    &id,
                    "skipped",
                    format!(
                        "保留了 {} 个与新版内容不同的现有文件，补充了 {} 个新文件；请手动合并升级",
                        summary.conflicting_files, summary.copied_files
                    ),
                ),
                Ok(_) => ConnectItem::new(&id, "connected", dest.display().to_string()),
                Err(error) => ConnectItem::new(&id, "failed", error.to_string()),
            }
        })
        .collect()
}

// ---------- Claude Code ----------

fn run_claude(claude: &Path, args: &[&str]) -> Result<std::process::Output, String> {
    let mut command = Command::new(claude);
    command.args(args);
    // npm-installed `claude` is a node script; it needs the same PATH it was found on.
    if let Some(path) = platform::tool_search_path() {
        command.env("PATH", path);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    command.output().map_err(|error| error.to_string())
}

fn connect_claude_code(exe: &Path) -> ConnectItem {
    let Some(claude) = find_claude() else {
        return ConnectItem::new(
            "claude-code",
            "skipped",
            "PATH 里没有找到 claude 命令（未安装 Claude Code）",
        );
    };
    let config = env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(dirs::home_dir);
    if let Some(result) =
        config.and_then(|dir| existing_claude_config_result(&dir.join(".claude.json"), exe))
    {
        return result.into_item("claude-code");
    }
    let exe_text = exe.to_string_lossy().into_owned();
    match run_claude(
        &claude,
        &[
            "mcp",
            "add",
            "--scope",
            "user",
            SERVER_NAME,
            "--",
            &exe_text,
        ],
    ) {
        Ok(output) if output.status.success() => {
            ConnectItem::new("claude-code", "connected", "已执行 claude mcp add")
        }
        Ok(output) => ConnectItem::new(
            "claude-code",
            "failed",
            String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        ),
        Err(error) => ConnectItem::new("claude-code", "failed", error),
    }
}

// ---------- orchestration ----------

fn state_path(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_data_dir()
        .ok()
        .map(|dir| dir.join(STATE_FILE))
}

fn read_state(app: &AppHandle) -> ConnectState {
    state_path(app)
        .and_then(|path| fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn should_write_state(items: &[ConnectItem]) -> bool {
    !items.iter().any(|item| item.status == "failed")
        && items
            .iter()
            .any(|item| item.status == "connected" && !item.id.starts_with("skill:"))
}

fn write_state(app: &AppHandle, items: &[ConnectItem]) {
    if let Some(path) = state_path(app) {
        let state = ConnectState {
            connected_version: should_write_state(items)
                .then(|| env!("CARGO_PKG_VERSION").to_owned()),
        };
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string(&state) {
            let _ = fs::write(path, text);
        }
    }
}

fn connect_all(app: &AppHandle) -> Vec<ConnectItem> {
    let mut items = Vec::new();
    let Some(exe) = locate_sidecar() else {
        items.push(ConnectItem::new(
            "sidecar",
            "failed",
            "找不到随安装包附带的 secrethub-mcp 程序",
        ));
        write_state(app, &items);
        return items;
    };
    items.push(connect_claude_code(&exe));
    let claude_desktop =
        dirs::config_dir().map(|dir| dir.join("Claude").join("claude_desktop_config.json"));
    items.push(match claude_desktop {
        Some(path) => merge_mcp_json(&path, &exe).into_item("claude-desktop"),
        None => ConnectItem::new("claude-desktop", "skipped", "找不到用户配置目录"),
    });
    let cursor = dirs::home_dir().map(|dir| dir.join(".cursor").join("mcp.json"));
    items.push(match cursor {
        Some(path) => merge_mcp_json(&path, &exe).into_item("cursor"),
        None => ConnectItem::new("cursor", "skipped", "找不到用户目录"),
    });
    let skills_dest = dirs::home_dir().map(|dir| dir.join(".claude").join("skills"));
    match (locate_skills(app), skills_dest) {
        (Some(source), Some(dest)) => items.extend(copy_skills(&source, &dest)),
        _ => items.push(ConnectItem::new(
            "skills",
            "failed",
            "找不到打包的 skills 或用户目录",
        )),
    }
    write_state(app, &items);
    items
}

#[tauri::command]
pub async fn ai_connect(app: AppHandle) -> Result<Vec<ConnectItem>, String> {
    tauri::async_runtime::spawn_blocking(move || connect_all(&app))
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn ai_connect_status(app: AppHandle) -> ConnectStatus {
    ConnectStatus {
        connected_version: read_state(&app).connected_version,
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
        sidecar_found: locate_sidecar().is_some(),
    }
}

/// Command-line flag used by the one-line installer: connect AI tools, print the result, exit.
pub const CLI_FLAG: &str = "--connect-ai";

pub fn cli_requested() -> bool {
    env::args().skip(1).any(|arg| arg == CLI_FLAG)
}

/// One JSON array on stdout; exit code 1 when any item failed. Nothing is "connected" if the
/// sidecar is missing, so that also counts as a failure.
pub fn cli_report(items: &[ConnectItem]) -> (String, i32) {
    let failed = !should_write_state(items);
    let text = serde_json::to_string(items).unwrap_or_else(|_| "[]".to_owned());
    (text, i32::from(failed))
}

/// Headless run: no window, no vault, no background jobs; only the same steps as the settings button.
pub fn run_cli(mut context: tauri::Context<tauri::Wry>) -> ! {
    context.config_mut().app.windows.clear();
    let code = match tauri::Builder::default().build(context) {
        Ok(app) => {
            let (text, code) = cli_report(&connect_all(app.handle()));
            println!("{text}");
            code
        }
        Err(error) => {
            eprintln!("{error}");
            2
        }
    };
    std::process::exit(code)
}

/// After an app upgrade, refresh skills and MCP paths if the user connected before.
pub fn refresh_after_upgrade(app: AppHandle) {
    let Some(previous) = read_state(&app).connected_version else {
        return;
    };
    if previous == env!("CARGO_PKG_VERSION") {
        return;
    }
    std::thread::spawn(move || {
        let _ = connect_all(&app);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn exe() -> PathBuf {
        PathBuf::from(r"C:\Program Files\SecretHub\secrethub-mcp.exe")
    }

    #[test]
    fn merge_skips_when_client_directory_is_missing() {
        let dir = tempdir().unwrap();
        let result = merge_mcp_json(&dir.path().join("Claude").join("c.json"), &exe());
        assert!(matches!(result, ConnectItemResult::Skipped(_)));
        assert!(!dir.path().join("Claude").exists());
    }

    #[test]
    fn merge_creates_file_in_existing_directory() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("mcp.json");
        assert!(matches!(
            merge_mcp_json(&file, &exe()),
            ConnectItemResult::Connected(_)
        ));
        let value: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(
            value["mcpServers"]["secrethub"]["command"],
            exe().to_string_lossy().as_ref()
        );
        assert_eq!(value["mcpServers"]["secrethub"]["args"], json!([]));
        assert!(!dir.path().join("mcp.json.bak").exists());
    }

    #[test]
    fn merge_keeps_other_keys_and_writes_backup() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("claude_desktop_config.json");
        let original = r#"{"theme":"dark","mcpServers":{"other":{"command":"x","args":["1"]}}}"#;
        fs::write(&file, original).unwrap();
        assert!(matches!(
            merge_mcp_json(&file, &exe()),
            ConnectItemResult::Connected(_)
        ));
        let value: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(value["theme"], "dark");
        assert_eq!(value["mcpServers"]["other"]["command"], "x");
        assert_eq!(
            value["mcpServers"]["secrethub"]["command"],
            exe().to_string_lossy().as_ref()
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("claude_desktop_config.json.bak")).unwrap(),
            original
        );
    }

    #[test]
    fn clients_preserve_conflicting_registrations_and_accept_identical_ones() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("config.json");
        let original = r#"{"mcpServers":{"secrethub":{"command":"custom"}}}"#;
        fs::write(&file, original).unwrap();
        assert!(matches!(
            merge_mcp_json(&file, &exe()),
            ConnectItemResult::Failed(_)
        ));
        assert!(matches!(
            existing_claude_config_result(&file, &exe()),
            Some(ConnectItemResult::Failed(_))
        ));
        assert_eq!(fs::read_to_string(&file).unwrap(), original);
        let file = dir.path().join("new.json");
        for _ in 0..2 {
            assert!(matches!(
                merge_mcp_json(&file, &exe()),
                ConnectItemResult::Connected(_)
            ));
        }
        assert!(matches!(
            existing_claude_config_result(&file, &exe()),
            Some(ConnectItemResult::Connected(_))
        ));
        assert!(!dir.path().join("new.json.bak").exists());
    }

    #[test]
    fn merge_preserves_an_existing_backup_and_saves_the_current_original() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("mcp.json");
        let backup = dir.path().join("mcp.json.bak");
        let original = "\u{feff}{\"theme\":\"dark\"}";
        fs::write(&file, original).unwrap();
        fs::write(&backup, "older backup").unwrap();
        assert!(matches!(
            merge_mcp_json(&file, &exe()),
            ConnectItemResult::Connected(_)
        ));
        assert_eq!(fs::read_to_string(&backup).unwrap(), "older backup");
        assert!(fs::read_dir(dir.path()).unwrap().flatten().any(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("mcp.json.bak.")
                && fs::read_to_string(entry.path()).unwrap() == original
        }));
    }

    #[test]
    fn merge_never_overwrites_invalid_json() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("mcp.json");
        fs::write(&file, "{ not json").unwrap();
        assert!(matches!(
            merge_mcp_json(&file, &exe()),
            ConnectItemResult::Failed(_)
        ));
        assert_eq!(fs::read_to_string(&file).unwrap(), "{ not json");
        assert!(!dir.path().join("mcp.json.bak").exists());
    }

    #[test]
    fn merge_rejects_non_object_shapes() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("mcp.json");
        fs::write(&file, r#"{"mcpServers":[]}"#).unwrap();
        assert!(matches!(
            merge_mcp_json(&file, &exe()),
            ConnectItemResult::Failed(_)
        ));
        fs::write(&file, "[]").unwrap();
        assert!(matches!(
            merge_mcp_json(&file, &exe()),
            ConnectItemResult::Failed(_)
        ));
    }

    fn make_source(root: &Path) {
        for name in SKILL_NAMES {
            fs::create_dir_all(root.join(name).join("references")).unwrap();
            fs::write(root.join(name).join("SKILL.md"), format!("new {name}")).unwrap();
            fs::write(root.join(name).join("references").join("a.md"), "ref").unwrap();
        }
    }

    #[test]
    fn skills_are_copied_without_replacing_existing_files() {
        let dir = tempdir().unwrap();
        let (source, dest) = (dir.path().join("src"), dir.path().join("dest"));
        make_source(&source);
        fs::create_dir_all(dest.join("secrethub-import")).unwrap();
        fs::write(dest.join("secrethub-import").join("stale.md"), "old").unwrap();
        fs::create_dir_all(dest.join("unrelated")).unwrap();
        fs::write(dest.join("unrelated").join("keep.md"), "keep").unwrap();
        let items = copy_skills(&source, &dest);
        assert_eq!(items.len(), SKILL_NAMES.len());
        assert!(items.iter().all(|item| item.status == "connected"));
        assert_eq!(
            fs::read_to_string(dest.join("secrethub-import").join("stale.md")).unwrap(),
            "old"
        );
        assert_eq!(
            fs::read_to_string(dest.join("secrethub-import").join("SKILL.md")).unwrap(),
            "new secrethub-import"
        );
        assert!(dest
            .join("secrethub-import")
            .join("references")
            .join("a.md")
            .exists());
        assert!(dest.join("unrelated").join("keep.md").exists());
    }

    #[test]
    fn skill_copy_preserves_custom_content_at_bundled_paths() {
        let dir = tempdir().unwrap();
        let (source, dest) = (dir.path().join("src"), dir.path().join("dest"));
        make_source(&source);
        fs::create_dir_all(dest.join("secrethub-import").join("references")).unwrap();
        fs::write(
            dest.join("secrethub-import").join("SKILL.md"),
            "user customization",
        )
        .unwrap();
        fs::write(
            dest.join("secrethub-import")
                .join("references")
                .join("a.md"),
            "user reference",
        )
        .unwrap();
        let items = copy_skills(&source, &dest);
        assert!(items
            .iter()
            .any(|item| item.id == "skill:secrethub-import" && item.status == "skipped"));
        assert_eq!(
            fs::read_to_string(dest.join("secrethub-import").join("SKILL.md")).unwrap(),
            "user customization"
        );
        assert_eq!(
            fs::read_to_string(
                dest.join("secrethub-import")
                    .join("references")
                    .join("a.md")
            )
            .unwrap(),
            "user reference"
        );
    }

    #[test]
    fn missing_source_skill_is_reported_failed() {
        let dir = tempdir().unwrap();
        let items = copy_skills(&dir.path().join("none"), &dir.path().join("dest"));
        assert!(items.iter().all(|item| item.status == "failed"));
    }

    #[cfg(windows)]
    #[test]
    fn junction_targets_are_skipped_and_not_deleted() {
        let dir = tempdir().unwrap();
        let (source, dest, dev) = (
            dir.path().join("src"),
            dir.path().join("dest"),
            dir.path().join("dev"),
        );
        make_source(&source);
        fs::create_dir_all(&dest).unwrap();
        fs::create_dir_all(&dev).unwrap();
        fs::write(dev.join("SKILL.md"), "dev copy").unwrap();
        let link = dest.join("secrethub-import");
        let made = Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(&dev)
            .output()
            .unwrap();
        assert!(made.status.success(), "mklink failed");
        assert!(is_link(&link));
        let items = copy_skills(&source, &dest);
        let linked = items
            .iter()
            .find(|item| item.id == "skill:secrethub-import")
            .unwrap();
        assert_eq!(
            (linked.status.as_str(), linked.detail.as_str()),
            ("skipped", "已链接开发目录")
        );
        assert_eq!(
            fs::read_to_string(dev.join("SKILL.md")).unwrap(),
            "dev copy"
        );
        assert!(is_link(&link));
        assert_eq!(
            items
                .iter()
                .filter(|item| item.status == "connected")
                .count(),
            SKILL_NAMES.len() - 1
        );
    }

    #[test]
    fn path_lookup_finds_matching_extension() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("claude.cmd"), "").unwrap();
        let path = env::join_paths([dir.path()]).unwrap();
        assert_eq!(
            find_in_path("claude", Some(path.clone()), &[".exe", ".cmd"]),
            Some(dir.path().join("claude.cmd"))
        );
        assert_eq!(find_in_path("claude", Some(path), &[".exe"]), None);
        assert_eq!(find_in_path("claude", None, &[".exe"]), None);
    }

    #[test]
    fn cli_report_rejects_failed_or_all_skipped_results() {
        let ok = vec![
            ConnectItem::new("claude-code", "skipped", "no claude"),
            ConnectItem::new("cursor", "connected", "ok"),
        ];
        let (text, code) = cli_report(&ok);
        assert_eq!(code, 0);
        let parsed: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(parsed[1]["id"], "cursor");
        assert_eq!(parsed[1]["status"], "connected");

        let bad = vec![ConnectItem::new("sidecar", "failed", "missing")];
        assert_eq!(cli_report(&bad).1, 1);
        let skipped = vec![ConnectItem::new("cursor", "skipped", "not installed")];
        assert_eq!(cli_report(&skipped).1, 1);
        assert_eq!(cli_report(&[]).1, 1);
        let partial = vec![
            ConnectItem::new("cursor", "connected", "ok"),
            ConnectItem::new("claude-code", "failed", "add failed"),
        ];
        assert_eq!(cli_report(&partial).1, 1);
    }

    #[test]
    fn connect_state_requires_a_connection_without_failures() {
        let connected = vec![ConnectItem::new("cursor", "connected", "ok")];
        let not_detected = vec![ConnectItem::new("claude-code", "skipped", "not installed")];
        let partial = vec![
            ConnectItem::new("cursor", "connected", "ok"),
            ConnectItem::new("claude-code", "failed", "add failed"),
        ];
        assert!(should_write_state(&connected));
        assert!(!should_write_state(&not_detected));
        assert!(!should_write_state(&partial));
        assert!(!should_write_state(&[]));
        assert_eq!(
            cli_report(&[ConnectItem::new("skill:example", "connected", "ok")]).1,
            1
        );
    }
}
