$ErrorActionPreference = 'Stop'
$scanRoots = @('apps', 'crates', 'tests', 'docs', 'scripts', 'skills', 'designs', '.ai-ledger', 'README.md', 'HANDOFF.md')
$fileList = @(& rg --files --hidden -g '!*.exe' -g '!*.blob' @scanRoots)
if ($LASTEXITCODE -gt 1) { throw 'Unable to enumerate source files' }
$secretPattern = 'TEST_SECRET_123456|BEGIN (RSA|OPENSSH|EC) PRIVATE KEY'
$privateEnvironmentPattern = '(?i)(?:[A-Z]:\\CCPJ\\|[A-Z]:\\Users\\Administrator\\|/Volumes/ZJ/|tx-bt|/www/wwwroot/updates\.9aizhuan\.com)'
$syntheticPatterns = @(
    '(?s)-----BEGIN OPENSSH PRIVATE KEY-----\\nFAKEFAKEFAKE\\n-----END OPENSSH PRIVATE KEY-----',
    '(?s)-----BEGIN OPENSSH PRIVATE KEY-----\\nOTHEROTHER\\n-----END OPENSSH PRIVATE KEY-----',
    '(?s)-----BEGIN OPENSSH PRIVATE KEY-----\\nFAKEKEYLINE1\\nFAKEKEYLINE2\\n-----END OPENSSH PRIVATE KEY-----',
    '(?s)-----BEGIN OPENSSH PRIVATE KEY-----\\nFAKEVAL-\{tag\}-LINE1\\nFAKEVAL-\{tag\}-LINE2\\n-----END OPENSSH PRIVATE KEY-----',
    '(?s)-----BEGIN OPENSSH PRIVATE KEY-----\\nFAKEVALORGANIZE\\n-----END OPENSSH PRIVATE KEY-----',
    '\.starts_with\("-----BEGIN OPENSSH PRIVATE KEY-----"\)',
    "'BEGIN OPENSSH PRIVATE KEY'",
    'sentinel `TEST_SECRET_123456`',
    'expected no `TEST_SECRET_123456`'
)
foreach ($relativePath in $fileList) {
    if ($relativePath -match '^tests[\\/]security[\\/]security_scan\.ps1$') { continue }
    $absolutePath = Join-Path (Get-Location) $relativePath
    $content = [IO.File]::ReadAllText($absolutePath)
    foreach ($syntheticPattern in $syntheticPatterns) { $content = [regex]::Replace($content, $syntheticPattern, '') }
    if ([regex]::IsMatch($content, $secretPattern)) { throw 'Sensitive sentinel found in source/test files' }
    if ([regex]::IsMatch($content, $privateEnvironmentPattern)) { throw 'Private checkout or publishing infrastructure reference found' }
}
$tracked = @(& git ls-files -- '.env' '*.env' '*.secrethub-backup' '**/.env' '**/*.env' '**/*.secrethub-backup')
if ($LASTEXITCODE -ne 0) { throw 'Unable to inspect tracked secret-bearing paths' }
if ($tracked.Count -gt 0) { throw 'Secret-bearing export is tracked by Git' }
Write-Output 'SecretHub security scan: clean'
