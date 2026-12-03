param(
    [Parameter(Mandatory = $true)][string]$Version
)

# Builds the Windows artifacts: zip and .msi, and signs them when
# WINDOWS_CERTIFICATE_BASE64 / WINDOWS_CERTIFICATE_PASSWORD are set.
$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $PSScriptRoot
$Out = Join-Path $Root "dist"
$Bin = Join-Path $Root "target\release\myshared.exe"

if (-not (Test-Path $Bin)) { throw "binary not found: $Bin" }
New-Item -ItemType Directory -Force -Path $Out | Out-Null

$Name = "myshared-$Version-x86_64-pc-windows-msvc"

Write-Host "== zip =="
Compress-Archive -Path $Bin -DestinationPath (Join-Path $Out "$Name.zip") -Force

Write-Host "== msi =="
$Obj = Join-Path $Root "obj"
New-Item -ItemType Directory -Force -Path $Obj | Out-Null
$Wxs = Join-Path $Root "wix\main.wxs"
$SrcDir = Join-Path $Root "target\release"
$Msi = Join-Path $Out "myshared-$Version-x86_64.msi"

candle.exe -nologo -arch x64 "-dVersion=$Version" "-dSourceDir=$SrcDir" -out "$Obj\" $Wxs
light.exe -nologo -out $Msi (Join-Path $Obj "main.wixobj")

if ($env:WINDOWS_CERTIFICATE_BASE64) {
    Write-Host "== signtool =="
    $pfx = Join-Path $env:RUNNER_TEMP "cert.pfx"
    [IO.File]::WriteAllBytes($pfx, [Convert]::FromBase64String($env:WINDOWS_CERTIFICATE_BASE64))
    & signtool sign /fd SHA256 /f $pfx /p $env:WINDOWS_CERTIFICATE_PASSWORD `
        /tr http://timestamp.digicert.com /td SHA256 $Msi
    & signtool verify /pa $Msi
}
else {
    Write-Host "== signtool skipped (WINDOWS_CERTIFICATE_BASE64 not set) =="
}

Get-ChildItem $Out | Format-Table Name, Length
(Get-FileHash -Algorithm SHA256 (Join-Path $Out "$Name.zip"), $Msi) |
    ForEach-Object { "$($_.Hash.ToLower())  $(Split-Path -Leaf $_.Path)" } |
    Set-Content (Join-Path $Out "SHA256SUMS.windows")
Get-Content (Join-Path $Out "SHA256SUMS.windows")
