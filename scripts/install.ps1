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
function Get-ConnectionOutcome($items, $exitCode) {
  $connectedCount = @($items | Where-Object { $_.status -eq 'connected' -and $_.id -notlike 'skill:*' }).Count
  $failedCount = @($items | Where-Object { $_.status -eq 'failed' }).Count
  $skippedCount = @($items | Where-Object { $_.status -eq 'skipped' }).Count
  $failed = $exitCode -ne 0 -or $failedCount -gt 0 -or $connectedCount -eq 0
  $status = if (-not $failed) { 'connected' } elseif ($connectedCount -gt 0) { 'partial-failure' } else { 'disconnected' }
  [pscustomobject]@{
    Status = $status
    ConnectedCount = $connectedCount
    FailedCount = $failedCount
    SkippedCount = $skippedCount
  }
}

& {
  $ErrorActionPreference = 'Stop'
  $ProgressPreference = 'SilentlyContinue' # Invoke-WebRequest is very slow on PowerShell 5.1 with the progress bar
  $scriptExitCode = 0
  $installSucceeded = $false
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
    $sha256 = [Security.Cryptography.SHA256]::Create()
    try {
      $stream = [IO.File]::OpenRead($setup)
      try {
        $hash = [BitConverter]::ToString($sha256.ComputeHash($stream)).Replace('-', '')
      } finally {
        $stream.Dispose()
      }
    } finally {
      $sha256.Dispose()
    }
    if ($hash -ne $info.sha256.ToUpperInvariant()) { throw "Checksum mismatch (got $hash). Nothing was installed." }

    Write-Host 'Installing ...'
    $install = Start-Process -FilePath $setup -ArgumentList '/S' -Wait -PassThru
    if ($install.ExitCode -ne 0) { throw "Installer exited with code $($install.ExitCode)." }
    $installSucceeded = $true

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
    $items = @()
    if ($text) {
      $items = @($text | ConvertFrom-Json)
      foreach ($item in $items) {
        Write-Host ('  {0,-30} {1,-10} {2}' -f $item.id, $item.status, $item.detail)
      }
    } else {
      $detail = if (Test-Path $err) { (Get-Content $err -Raw -Encoding UTF8) } else { '' }
      Write-Warning "Connecting AI tools printed nothing (exit $($connect.ExitCode)). $detail"
    }

    $connection = Get-ConnectionOutcome $items $connect.ExitCode
    $connectionFailed = $connection.Status -ne 'connected'

    Start-Process -FilePath $exe
    Write-Host ''
    if ($connectionFailed) {
      if ($connection.Status -eq 'partial-failure') {
        Write-Host "SecretHub $($info.version) is installed, but AI tool connection partially failed ($($connection.ConnectedCount) connected, $($connection.FailedCount) failed, $($connection.SkippedCount) not detected)." -ForegroundColor Yellow
      } else {
        Write-Host "SecretHub $($info.version) is installed, but no AI tools were connected ($($connection.FailedCount) failed, $($connection.SkippedCount) not detected)." -ForegroundColor Yellow
      }
      Write-Host 'Retry: open SecretHub > Settings > Connect AI tools. Keep this window open to see the failure status.'
      $scriptExitCode = 1
    } else {
      Write-Host "SecretHub $($info.version) is installed and connected." -ForegroundColor Green
      Write-Host 'Next: set your master password in the SecretHub window, then restart Claude Code / Claude Desktop / Cursor.'
    }
  } catch {
    if ($installSucceeded) {
      Write-Host "SecretHub installer finished, but AI tool connection could not be confirmed: $($_.Exception.Message)" -ForegroundColor Yellow
      Write-Host 'Retry: open SecretHub > Settings > Connect AI tools.'
    } else {
      Write-Host "SecretHub install failed: $($_.Exception.Message)" -ForegroundColor Red
      Write-Host 'If SecretHub is already installed, retry from SecretHub > Settings > Connect AI tools.'
    }
    $scriptExitCode = 1
  } finally {
    Remove-Item -Recurse -Force -Path $tmp -ErrorAction SilentlyContinue
  }
  if ($scriptExitCode -ne 0) { throw 'SecretHub setup incomplete. See the preceding details.' }
}
