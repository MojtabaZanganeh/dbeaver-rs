param([switch]$Stop)

# Hosted Actions only. Never initialize or change a developer's PostgreSQL service.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'This PostgreSQL fixture is for hosted Actions only.' }
$pgDataPath = Join-Path $env:RUNNER_TEMP 'workbench-pg-data'
$pgLogPath = Join-Path $env:RUNNER_TEMP 'workbench-pg.log'
if ($Stop -and -not (Test-Path -LiteralPath (Join-Path $pgDataPath 'postmaster.pid'))) { return }

# Inspect the binaries actually present on this runner. The image inventory is
# not a guarantee that a specific PostgreSQL installation path still exists.
$pgCandidates = [System.Collections.Generic.List[string]]::new()
if ($env:CI_PG_BIN) { $pgCandidates.Add($env:CI_PG_BIN) }
if ($env:PGBIN) { $pgCandidates.Add($env:PGBIN) }
$pgOnPath = Get-Command pg_ctl.exe -CommandType Application -ErrorAction SilentlyContinue
if ($pgOnPath) { $pgCandidates.Add((Split-Path -Parent $pgOnPath.Source)) }
$pgInstallRoot = Join-Path $env:ProgramFiles 'PostgreSQL'
if (Test-Path -LiteralPath $pgInstallRoot) {
    Get-ChildItem -LiteralPath $pgInstallRoot -Directory | ForEach-Object {
        $pgCandidates.Add((Join-Path $_.FullName 'bin'))
    }
}
$pgBinPath = $null
$pgVersion = $null
foreach ($pgCandidate in ($pgCandidates | Select-Object -Unique)) {
    $pgCandidateControl = Join-Path $pgCandidate 'pg_ctl.exe'
    if (-not (Test-Path -LiteralPath $pgCandidateControl -PathType Leaf)) { continue }
    $pgCandidateVersion = & $pgCandidateControl --version
    if ($LASTEXITCODE -eq 0 -and $pgCandidateVersion -match '\b17\.') {
        $pgBinPath = (Resolve-Path -LiteralPath $pgCandidate).Path
        $pgVersion = $pgCandidateVersion
        break
    }
}
if (-not $pgBinPath) { throw 'The Windows runner has no usable PostgreSQL 17 binaries.' }
foreach ($pgTool in 'pg_ctl.exe', 'initdb.exe', 'createdb.exe', 'psql.exe') {
    if (-not (Test-Path -LiteralPath (Join-Path $pgBinPath $pgTool) -PathType Leaf)) {
        throw "Missing PostgreSQL fixture tool: $pgTool in $pgBinPath"
    }
}
$pgControl = Join-Path $pgBinPath 'pg_ctl.exe'
Write-Host "PostgreSQL executable: $pgControl ($pgVersion)"
if ($Stop) {
    if (Test-Path -LiteralPath (Join-Path $pgDataPath 'postmaster.pid')) {
        & $pgControl -D $pgDataPath -w -t 20 -m immediate stop
        if ($LASTEXITCODE -ne 0) { throw 'The disposable PostgreSQL cluster did not stop.' }
    }
    return
}
# Persist the detected path before startup so the always-run cleanup can also
# stop a cluster whose fixture SQL or environment setup subsequently failed.
Add-Content -LiteralPath $env:GITHUB_ENV -Value "CI_PG_BIN=$pgBinPath" -Encoding utf8NoBOM
$pgPasswordPath = Join-Path $env:RUNNER_TEMP 'workbench-pg-password.txt'
Set-Content -LiteralPath $pgPasswordPath -Value 'disposable_admin_ci_only' -Encoding utf8NoBOM
& (Join-Path $pgBinPath 'initdb.exe') -D $pgDataPath -U ci_admin --encoding=UTF8 --no-locale --auth=scram-sha-256 --pwfile=$pgPasswordPath
if ($LASTEXITCODE -ne 0) { throw 'The disposable PostgreSQL cluster could not be initialized.' }
Remove-Item -LiteralPath $pgPasswordPath
# A separate data directory and loopback port leave the image's disabled service alone.
& $pgControl -D $pgDataPath -l $pgLogPath -w -t 30 -o '-h 127.0.0.1 -p 55432' start
if ($LASTEXITCODE -ne 0) {
    if (Test-Path -LiteralPath $pgLogPath) { Get-Content -LiteralPath $pgLogPath -Tail 50 }
    throw 'The disposable PostgreSQL cluster could not start.'
}
$env:PGPASSWORD = 'disposable_admin_ci_only'
$env:PGCLIENTENCODING = 'UTF8'
& (Join-Path $pgBinPath 'createdb.exe') -h 127.0.0.1 -p 55432 -U ci_admin workbench_ci
if ($LASTEXITCODE -ne 0) { throw 'The disposable PostgreSQL database could not be created.' }
& (Join-Path $pgBinPath 'psql.exe') --no-psqlrc -h 127.0.0.1 -p 55432 -U ci_admin -d workbench_ci --set ON_ERROR_STOP=1 --file (Join-Path $PSScriptRoot 'postgres-fixture.sql')
if ($LASTEXITCODE -ne 0) { throw 'The disposable PostgreSQL fixture SQL failed.' }
@(
    'CI_PG_HOST=127.0.0.1'
    'CI_PG_PORT=55432'
    'CI_PG_DATABASE=workbench_ci'
    'CI_PG_USER=ci_reader'
    'CI_PG_PASSWORD=disposable_reader_ci_only'
) | Add-Content -LiteralPath $env:GITHUB_ENV -Encoding utf8NoBOM
Write-Host "Disposable PostgreSQL ready: $pgVersion"
