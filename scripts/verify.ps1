$ErrorActionPreference = "Stop"
Set-Location (Join-Path $PSScriptRoot "..")
function Step($m) { Write-Host "`n==> $m" }
function Run([string]$cmd, [string[]]$a) { & $cmd @a; if ($LASTEXITCODE -ne 0) { throw "$cmd failed" } }
if (Test-Path app/package.json) {
  if (-not (Test-Path app/node_modules)) { Step "npm ci"; Run npm @("--prefix","app","ci") }
  Step "frontend lint";  Run npm @("--prefix","app","run","lint")
  Step "frontend test";  Run npm @("--prefix","app","test")
  Step "frontend build"; Run npm @("--prefix","app","run","build")
}
Step "cargo fmt";    Run cargo @("fmt","--all","--","--check")
Step "cargo clippy"; Run cargo @("clippy","--workspace","--all-targets","--","-D","warnings")
Step "cargo test";   Run cargo @("test","--workspace")
Write-Host "`nVERIFY OK"
