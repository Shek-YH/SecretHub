# 交接记录（HANDOFF）

> 推送前由 Claude 更新；另一台电脑打开 Claude 会话时会自动读到这里。

## 当前进度
- **2026-12-01 Windows，分支 `claude/secrethub-white-screen-debug-535a10`**：修复白屏。根因：11-30 系统虚拟内存耗尽，WebView2 以 0xe0000008（OOM）崩溃，主进程不处理，窗口永久白屏而后台/MCP 照常运行。新增 `webview_recovery.rs`（仅 Windows，`webview2-com 0.39`）：渲染进程退出/卡死 → Reload；浏览器进程退出 → `request_restart`（启动不足 60 秒不重启，防循环）。验证：Rust 186 全过；用独立 identifier 的调试版实测杀渲染进程能重载、杀浏览器进程能自动重启。macOS 未处理。
- **2026-11-30 Windows，分支 `claude/single-command-install-mcp-d97ab9`（未合入 main）**：Windows 一条命令安装 `irm https://updates.9aizhuan.com/secrethub/install.ps1 | iex`。桌面端新增 `--connect-ai` 无窗口模式（`connect.rs` 的 `run_cli`，复用「连接 AI 工具」，stdout 输出 JSON，有失败项退出码 1）；`scripts/install.ps1`（读 `install.json` → 下载并校验 SHA-256 → `/S` 静默安装 → 从注册表 `InstallLocation` 找 exe → `--connect-ai` → 启动应用；纯 ASCII，`SECRETHUB_INSTALL_BASE` 可改下载源用于测试）；`release-windows.ps1` 生成并上传 `install.json`、`install.ps1`；USAGE §1.0。验证：Rust 183 全过；无 sidecar 下跑 `--connect-ai` 无窗口、JSON 正常、退出码 1；本地服务器跑 `irm | iex` 校验码错误/非法文件名均拒绝。**未做**：干净机器上完整安装+注册实测、服务器上 `.ps1` 的 Content-Type 实测。Mac 版（`install.sh`）未做。
- **2026-11-27 Windows**：main 合入本地分支 `claude/click-view-no-response-5b5602`（AI 导入提示「查看」清空筛选并选中导入的第一条；`App.tsx` 冲突已解决，保留 main 的安全录入横幅）；`.gitignore` 加 graphify-out。验证：Rust 303、前端 212、MCP 322 全过（MCP 测试跑的是 `apps/mcp/dist`，**先 `npm run mcp:build` 再测**，否则会跑旧编译产物）。界面未目视。分支 `claude/secrethub-export-autotodo-e27656` 上另有 WIP 提交 `05e3fe1`（解锁窗口改为居中浮层弹窗，未合入、未目视，仅本机）。
- 分支 `claude/project-optimization-71eb64`（2026-11-23）已由 PR #4 合入 main（`c95653a`）：同名 Key 导出、顶栏提示、两类不稳定测试修复。
- **官网与 App 内链接（2026-11-22）**：官网 https://secrethub.bigstoneopc.com 已上线（仓库 bigstoneopc-sites 的 `sites/secrethub`，含 /privacy /terms /support 及 /zh/；Windows 下载指向 `updates.9aizhuan.com/secrethub/SecretHub-setup-latest.exe`，macOS 标「即将推出」，Mac 版发布后改该站 `product.json`）。App「设置」页新增 `AboutLinks.tsx`（官网/隐私政策/用户协议/帮助，随语言跳转，经 `openExternalUrl`）。更新源 `updates.9aizhuan.com` 未改。前端 tsc 通过、215 项测试通过；界面未在真实桌面窗口目视。隐私政策里写了「模型目录远程更新仅在配置了 `SECRETHUB_CATALOG_URL` 的构建中发生」，若以后正式启用该地址，需同步更新政策。
- **macOS 版（2026-11-19，Mac 上完成，未发布）**：Mac 上 `tauri dev` 能启动，`tauri build` 产出 `SecretHub.app` + `SecretHub_<版本>_aarch64.dmg`（`release-macos.sh` 下为 Developer ID 签名 + 公证）。改动：
  - MCP 数据目录按平台计算（`apps/mcp/src/data-dir.ts`）：Mac 为 `~/Library/Application Support/com.secrethub.desktop`，Windows 行为不变；
  - SEA sidecar 支持 Mac（`apps/mcp/scripts/sea-platform.mjs`）：自动下载 nodejs.org 官方 Node 22.23.3（校验 SHA-256，Homebrew 的 node 不能用），Mach-O 注入 + ad-hoc 签名；
  - `tauri.macos.conf.json`（只在 Mac 合并）：app+dmg、`entitlements.plist`（allow-jit，**没有它打包后的 sidecar 一启动就 SIGTRAP**）、Mac 独立更新清单 `latest-macos.json`；
  - Rust `platform.rs` 集中平台差异：sidecar 文件名、开发期 sidecar 按目标三元组查找、Mac GUI 启动 PATH 补 `~/.local/bin` `/opt/homebrew/bin` 等以找到 `claude`、Mac 装更新后由应用自己重启（`INSTALLER_RESTARTS_APP`）；
  - 发布脚本 `scripts/release-macos.sh`（用测试密钥 dry-run 跑通）；`docs/USAGE.md` §1.3、§6.2 已补。
  - 验证（Mac）：Rust 302 全过，前端 210 全过，MCP 320 全过（含 import-skill，Mac 是 LF 检出），sidecar smoke（独立二进制与 .app 内均通过）。**界面未由 AI 截图验证**（用户未授权 computer-use 操作该窗口），需用户在 Mac 上看一眼。
- 分支 `claude/secrethub-export-autotodo-e27656`（基于 main `43fac4f`）：MCP 同名变量冲突改为**分批导出**。`secrethub_prepare_project_env` 遇到同名变量来自不同来源时，自动拆成多个计划（返回 `requestIds`），每个计划在 Desktop 单独确认。MCP 测试 155 项通过（仅 import-skill CRLF 用例失败，既有问题），tsc 通过。
- 已修复（2026-11-23，分支 `claude/project-optimization-71eb64`）：普通 API Key 走 `secret_ids` 时的同名检查。`precheckPlan` 现在也登记普通条目的 `envKey`/模型变量/地址变量，同名冲突会像 bindings 一样自动拆成多个计划；补了测试。
- **已发布 0.1.1**（2026-11-17，main `9ae27d6`，PR #3 已合并）：**安全录入表单**。新 MCP 工具 `secrethub_request_input` / `secrethub_get_input_status`；Desktop 新模块 `secure_input.rs` + 前端 `SecureInput.tsx`，验证（登录接口 / 大模型 `/models`）通过才写库，走 AI 导入批次可撤销；新 skill `secrethub-secure-input`（「连接 AI 工具」现复制 6 个 skill）。测试：Rust 全过、前端 210、MCP 新增 24 条 + smoke；dev 模式端到端（锁定横幅 → 解锁自动弹表单 → 假密码 401 提示 → 取消得 cancelled）已跑通。
- 分支 `feat/simplify-entry-and-providers`（PR #2，基于 PR #1 的分支 `fix/p0-mcp-env-merge-provider-catalog`），全部测试通过（Rust 289、前端 200、MCP 268、smoke）：
  - 常用 10 家服务商、按类型录入、配置组导出、AI 整理导入（打码视图 + 护栏 + 批次撤销）、带注释导出；
  - **可分发安装包**：MCP 打成单文件 exe（Node SEA，sidecar `secrethub-mcp.exe`），用户无需装 Node；设置页「连接 AI 工具」一键注册 Claude Code / Claude Desktop / Cursor 的 MCP 并复制 5 个 skill；
  - **静默自动更新**（tauri-plugin-updater）：启动 3 秒后 + 每小时检查，静默下载，顶栏「更新」按钮，退出时静默安装；NSIS 当前用户安装、中文、安装前结束 sidecar 进程。
  - 更新地址：`https://updates.9aizhuan.com/secrethub/latest.json`（腾讯宝塔服务器 `tx-bt` 的静态站点 `/www/wwwroot/updates.9aizhuan.com`，每个产品一个子目录；DNSPod A 记录 + acme.sh Let's Encrypt 证书自动续期，已验证 HTTPS 200）。
- 使用说明 `docs/USAGE.md`（§6.1 发布安装包与自动更新）。

## 下一步
- 白屏修复：合入 main 后随下个版本发布；本机运行中的 0.1.1 需手动重启才能恢复界面。
- 一条命令安装：合入 main → 发 0.1.2（`release-windows.ps1`，需用户同意）→ 在干净 Windows 虚拟机跑 `irm .../install.ps1 | iex` 实测（不要在本机装）。0.1.1 没有 `--connect-ai`，服务器上没有 `install.json` 前命令不可用。之后可做 Mac `install.sh`、官网下载页加这条命令。
- **Mac 版签名/公证（2026-11-19 已配好）**：更新私钥在 Mac `~/.tauri/secrethub-updater.key`（与应用公钥 ID `5F7FCDD1E5402B44` 一致）。Developer ID Application 证书（团队 853LA3T8VM，到期 2027-12-19）已导入登录钥匙串，私钥/CSR/证书备份在 `~/.config/secrethub-release/devid/`；公证 API Key `PNLMYNR4SZ`（Developer 角色）的 .p8 在 `~/.appstoreconnect/private_keys/`，配置在 `~/.config/secrethub-release/macos.env`（都不进 git）。首次正式构建（`release-macos.sh --dry-run`）全流程通过：.app 与 .dmg 均公证 Accepted 并 staple，`spctl` 显示 `source=Notarized Developer ID`；只是没上传。正式发布去掉 `--dry-run` 即可（需用户同意）。**待用户**：在 Mac 上打开 `target/release/bundle/macos/SecretHub.app` 看界面、测「连接 AI 工具」；把 `devid.key` 与 .p8 离线备份（.p8 苹果只给下载一次）。
- Mac 首发：`bash scripts/release-macos.sh --notes "..." --dry-run` → 去掉 `--dry-run`；之后用两个版本在另一台 Mac 实测升级。Intel Mac 暂不支持（只打 aarch64）。
- Windows 已回归（62d6c16）：`build:sea` + SEA smoke 通过、Rust 303 全过、MCP 仅 import-skill CRLF 既有失败。**未做**：Windows `tauri build`（NSIS）和前端测试（该 worktree 未 `npm --prefix apps/desktop ci`；本次未改前端代码）。
- 0.1.1 已上线：把全局 CLAUDE.md 第 18 节改成调用 `secrethub_request_input`（由主会话处理），再停用 `F:\AIrules\secure-input` 临时方案。
- 本机 SecretHub 跑的是 `F:\CCPJ\SecretHub\target\release\secrethub-desktop.exe`（不是安装版，不会自动更新）；要用上新表单需在主目录拉 main 后重新构建，或在另一台机器装 0.1.1。
- 已修复（2026-11-18）：`organize_fixture` 偶发失败。根因是导出顺序跟随 `list_metadata`（`updated_at DESC`，秒级），写入跨秒时分组顺序会变，测试却假设「野草云宝塔面板」前面一定有空行；已改成与顺序无关的断言。
- 真机试一次有效大模型 Key 的「获取模型列表」（单测用的是本地假服务）。
- 已发布 0.1.0（2026-11-16）、0.1.1（2026-11-17）：安装包固定下载链接 https://updates.9aizhuan.com/secrethub/SecretHub-setup-latest.exe（发布脚本每次自动更新这个软链接），已写入飞书「线上网站与管理后台」表格。
- 升级链路要连发两个版本，在**另一台干净机器或虚拟机**上装旧版再测升级；本机正在使用 SecretHub，不要在本机装安装包。
- 真机测「连接 AI 工具」按钮、按类型添加、AI 导入通知与撤销。
- 已修复（2026-11-23）：顶栏操作提示（撤销导入成功、加载失败等）原来只在 API Key 页显示，现在所有页面都显示，切换页面时清空。
- 合并顺序：先合 PR #1，再合 PR #2（普通 merge，不要 squash）。

## 注意事项
- 新电脑先执行 `npm --prefix apps/desktop ci`、`npm --prefix apps/mcp ci`、`npm --prefix apps/mcp run build`；打包前再 `npm --prefix apps/mcp run build:sea`。
- **更新签名私钥** `C:\Users\Administrator\.tauri\secrethub-updater.key`（无密码，不进 git）：丢了老版本就收不到更新，需用户离线备份；在 Mac 上发版也要同一个文件。
- 在 PowerShell 手动 `tauri build` 会因空的 `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` 卡住，用发布脚本。
- 安装包未做代码签名（用户决定先不签），会有 SmartScreen 提示；SEA 注入后 node.exe 原签名失效，可能被杀软误报。
- import-skill front matter 用例已改为先统一换行再断言，Windows CRLF 检出下也能通过（2026-11-23）。前端 vitest `testTimeout` 调到 20 秒，消除负载下 userEvent 表单用例偶发超时。
- Mac：Rust 用 Homebrew 的 rustup（已写入 `~/.zprofile` 的 PATH）；`apps/mcp/build/node-dist/` 缓存了官方 Node，勿删也无需提交。Mac 上数据目录与开发版共用 `~/Library/Application Support/com.secrethub.desktop`（目前只有空测试库）。
- 不要读取用户资料目录里的文件内容；导入一律走 secrethub-import skill。
- `catalog-public-key.txt` 仍是开发用公钥；发布前需 `catalog:keygen`。

<!-- repo-sync:machines:start -->
## 各电脑本地路径
| 电脑 | 本地路径 | 分支 | 最后更新 |
|---|---|---|---|
| Windows | `F:\CCPJ\SecretHub\.claude\worktrees\secrethub-white-screen-debug-535a10` | claude/secrethub-white-screen-debug-535a10 | 2026-12-01 10:54 |
| Mac | `/Volumes/ZJ/AIPG/SecretHub` | claude/secrethub-export-autotodo-e27656 | 2026-11-22 00:00 |
<!-- repo-sync:machines:end -->
