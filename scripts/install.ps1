# SecretHub one-line installer for Windows (current user, no admin rights needed):
#
#   irm https://updates.9aizhuan.com/secrethub/install.ps1 | iex
#
# 1. reads install.json (version, installer file name, SHA-256) published by scripts/release-windows.ps1
# 2. downloads the installer, checks the SHA-256, installs silently
# 3. runs `secrethub-desktop.exe --connect-ai`: registers the MCP server with Claude Code / Claude Desktop /
#    Cursor and copies the skills (same code as Settings > Connect AI tools)
# 4. starts SecretHub so the user can set the master password
#
# Kept ASCII-only on purpose: `irm | iex` may decode the script with the wrong code page.
# SECRETHUB_INSTALL_BASE overrides the download directory (used for local testing).
& {
  $ErrorActionPreference = 'Stop'
  $ProgressPreference = 'SilentlyContinue' # Invoke-WebRequest is very slow on PowerShell 5.1 with the progress bar
  [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

  $base = if ($env:SECRETHUB_INSTALL_BASE) { $env:SECRETHUB_INSTALL_BASE.TrimEnd('/') } else { 'https://updates.9aizhuan.com/secrethub' }
  $tmp = Join-Path ([IO.Path]::GetTempPath()) ('secrethub-install-' + [guid]::NewGuid().ToString('N'))

  try {
    if (-not [Environment]::Is64BitOperatingSystem) { throw 'SecretHub needs 64-bit Windows.' }

    $info = Invoke-RestMethod -UseBasicParsing "$base/install.json"
    if ($info.file -notmatch '^[A-Za-z0-9._-]+\.exe$') { throw "install.json has an invalid file name: $($info.file)" }
    if ($info.sha256 -notmatch '^[0-9A-Fa-f]{64}$') { throw 'install.json has no valid sha256.' }

    New-Item -ItemType Directory -Path $tmp | Out-Null
    $setup = Join-Path $tmp $info.file
    Write-Host "Downloading SecretHub $($info.version) ..."
    Invoke-WebRequest -UseBasicParsing "$base/$($info.file)" -OutFile $setup
    $hash = (Get-FileHash -Algorithm SHA256 $setup).Hash
    if ($hash -ne $info.sha256.ToUpperInvariant()) { throw "Checksum mismatch (got $hash). Nothing was installed." }

    Write-Host 'Installing ...'
    $install = Start-Process -FilePath $setup -ArgumentList '/S' -Wait -PassThru
    if ($install.ExitCode -ne 0) { throw "Installer exited with code $($install.ExitCode)." }

    $uninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\SecretHub'
    $dir = (Get-ItemProperty -Path $uninstallKey -ErrorAction SilentlyContinue).InstallLocation
    $dir = if ($dir) { $dir.Trim('"') } else { Join-Path $env:LOCALAPPDATA 'SecretHub' }
    $exe = Join-Path $dir 'secrethub-desktop.exe'
    if (-not (Test-Path $exe)) { throw "SecretHub was not found at $exe after installing." }

    Write-Host 'Connecting AI tools (MCP server + skills) ...'
    $out = Join-Path $tmp 'connect.json'
    $err = Join-Path $tmp 'connect.err'
    $connect = Start-Process -FilePath $exe -ArgumentList '--connect-ai' -Wait -PassThru -NoNewWindow `
      -RedirectStandardOutput $out -RedirectStandardError $err
    $text = if (Test-Path $out) { Get-Content $out -Raw -Encoding UTF8 } else { '' }
    if ($text) {
      foreach ($item in ($text | ConvertFrom-Json)) {
        Write-Host ('  {0,-30} {1,-10} {2}' -f $item.id, $item.status, $item.detail)
      }
    } else {
      $detail = if (Test-Path $err) { (Get-Content $err -Raw -Encoding UTF8) } else { '' }
      Write-Warning "Connecting AI tools printed nothing (exit $($connect.ExitCode)). $detail"
    }
    if ($connect.ExitCode -ne 0) {
      Write-Warning 'Some AI tools were not connected. Open SecretHub > Settings > Connect AI tools to retry.'
    }

    Start-Process -FilePath $exe
    Write-Host ''
    Write-Host "SecretHub $($info.version) is installed." -ForegroundColor Green
    Write-Host 'Next: set your master password in the SecretHub window, then restart Claude Code / Claude Desktop / Cursor.'
  } catch {
    Write-Host "SecretHub install failed: $($_.Exception.Message)" -ForegroundColor Red
  } finally {
    Remove-Item -Recurse -Force -Path $tmp -ErrorAction SilentlyContinue
  }
}
