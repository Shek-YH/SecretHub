$ErrorActionPreference = 'Stop'
$source = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'install.ps1') -Raw
$tokens = $null
$parseErrors = $null
$ast = [System.Management.Automation.Language.Parser]::ParseInput($source, [ref]$tokens, [ref]$parseErrors)
if ($parseErrors.Count -gt 0) { throw ($parseErrors -join "`n") }
$functionAst = $ast.Find({ param($node) $node -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $node.Name -eq 'Get-ConnectionOutcome' }, $true)
if (-not $functionAst) { throw 'Get-ConnectionOutcome was not found.' }
. ([scriptblock]::Create($functionAst.Extent.Text))

$allSkipped = @( [pscustomobject]@{ status = 'skipped' }, [pscustomobject]@{ status = 'skipped' } )
$outcome = Get-ConnectionOutcome $allSkipped 0
if ($outcome.Status -ne 'disconnected') { throw 'All-skipped result must be disconnected.' }

$partialFailure = @( [pscustomobject]@{ status = 'connected' }, [pscustomobject]@{ status = 'failed' }, [pscustomobject]@{ status = 'skipped' } )
$outcome = Get-ConnectionOutcome $partialFailure 1
if ($outcome.Status -ne 'partial-failure') { throw 'Mixed connected and failed result must be a partial failure.' }
if ($outcome.ConnectedCount -ne 1 -or $outcome.FailedCount -ne 1 -or $outcome.SkippedCount -ne 1) { throw 'Partial result counts are incorrect.' }

$discoveredAndConnected = @( [pscustomobject]@{ status = 'connected' }, [pscustomobject]@{ status = 'skipped' } )
$outcome = Get-ConnectionOutcome $discoveredAndConnected 0
if ($outcome.Status -ne 'connected') { throw 'A successful connection with undetected clients must remain connected.' }

$emptyResult = Get-ConnectionOutcome @() 0
if ($emptyResult.Status -ne 'disconnected') { throw 'An empty result must be disconnected.' }
$skillsOnly = Get-ConnectionOutcome @([pscustomobject]@{id='skill:example'; status='connected'}) 0
if ($skillsOnly.Status -ne 'disconnected') { throw 'Skills alone must not count as an MCP connection.' }

Write-Output 'Installer connection outcome simulations passed.'
