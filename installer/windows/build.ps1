# Run in PowerShell 7 on x64 Windows after npm ci in apps/desktop.
[CmdletBinding()]
param([switch] $SmokeTest)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if (!$IsWindows -or [Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture -ne 'X64') {
    throw 'Build the x64 installer on x64 Windows.'
}
if ($SmokeTest -and ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted')) {
    throw 'Installation tests require a disposable GitHub-hosted Windows runner.'
}
$root = (Resolve-Path "$PSScriptRoot/../..").Path
$app = "$root/apps/desktop"
$tauri = "$app/src-tauri"
$stage = "$tauri/payload"
$out = "$PSScriptRoot/dist"
$hostDigest = '1d7fed8beecd5889dc7ff14cf9f42d6d38f37c3066c13c6c2a5f4e91847e0ccf'
$clientDigest = '6f91d268b41ed5ca8066d9d7578dc403b8db190991ff48f00b1700465f8f7ebf'
function Save-VerifiedAsset([string]$Url, [string]$Destination, [string]$Digest) {
    Invoke-WebRequest -Uri $Url -OutFile $Destination -MaximumRetryCount 3 -RetryIntervalSec 5
    if ((Get-FileHash -LiteralPath $Destination -Algorithm SHA256).Hash -ne $Digest) {
        throw "Digest mismatch for $Url"
    }
}
if (Test-Path -LiteralPath $stage) { throw "Build from a clean checkout. Staging directory already exists at $stage" }
$work = New-Item -ItemType Directory -Path (Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString()))
$null = New-Item -ItemType Directory -Path $stage
$null = New-Item -ItemType Directory -Path $out -Force
Save-VerifiedAsset 'https://github.com/SunshineStream/Sunshine/releases/download/v2026.914.233613/Sunshine-Windows-AMD64-installer.msi' "$stage/Sunshine.msi" $hostDigest
Save-VerifiedAsset 'https://github.com/moonlight-stream/moonlight-qt/releases/download/v6.2.0/MoonlightPortable-x64-6.2.0.zip' "$work/Moonlight.zip" $clientDigest
Expand-Archive -LiteralPath "$work/Moonlight.zip" -DestinationPath "$work/client"
$client = @(Get-ChildItem -LiteralPath "$work/client" -Recurse -File -Filter Moonlight.exe)
if ($client.Count -ne 1) { throw 'Expected exactly one x64 controller executable.' }
Copy-Item -LiteralPath $client[0].Directory.FullName -Destination "$stage/Moonlight" -Recurse
& "$PSScriptRoot/voice.ps1" -Destination "$stage/Voice"
Copy-Item -LiteralPath "$root/LICENSE","$root/THIRD_PARTY_NOTICES.md","$PSScriptRoot/SOURCES.txt" -Destination $stage
$commit = git -C $root rev-parse HEAD
if ($LASTEXITCODE -ne 0) { throw 'Expected a Git checkout' }
Add-Content -LiteralPath "$stage/SOURCES.txt" -Value "NodeDesk source for this build https://github.com/berkkarabacak/nodedesk/tree/$commit"
Push-Location $app
try {
    npm.cmd run tauri build -- --bundles nsis --config "$PSScriptRoot/bundle.json"
    if ($LASTEXITCODE -ne 0) { throw 'Tauri build failed.' }
} finally { Pop-Location }
$setups = @(Get-ChildItem -LiteralPath "$tauri/target/release/bundle/nsis" -File -Filter '*x64*setup.exe')
if ($setups.Count -ne 1) { throw 'Expected a single Windows x64 setup file.' }
$setup = "$out/NodeDesk-Setup-x64.exe"
Copy-Item -LiteralPath $setups[0].FullName -Destination $setup -Force
if ((Get-Item -LiteralPath $setup).Length -lt 150MB) { throw 'Offline Windows runtime or streaming payload missing.' }
if ($SmokeTest) {
    $target = Join-Path $env:LOCALAPPDATA 'NodeDesk'
    if (Test-Path -LiteralPath $target) { throw 'Test machine already has NodeDesk.' }
    $install = Start-Process -FilePath $setup -ArgumentList '/S' -PassThru -Wait -WindowStyle Hidden
    if ($install.ExitCode -ne 0) { throw "Setup failed with $($install.ExitCode)" }
    foreach ($path in @('nodedesk.exe','payload/Sunshine.msi','payload/Moonlight/Moonlight.exe','payload/SOURCES.txt','payload/LICENSE',
        'payload/Voice/NodeDesk.Voice.exe','payload/Voice/libvosk.dll','payload/Voice/model/am/final.mdl','payload/Voice/Voice-Apache-2.0.txt')) {
        if (!(Test-Path -LiteralPath "$target/$path" -PathType Leaf)) { throw "Missing $path after installation" }
    }
    if ((Get-FileHash -LiteralPath "$target/payload/Sunshine.msi").Hash -ne $hostDigest) { throw 'Embedded MSI mismatch' }
    if (Test-Path -LiteralPath "$env:ProgramFiles/Sunshine/sunshine.exe") { throw 'Host installed before consent.' }
    Push-Location "$target/payload/Voice"
    try {
        & "$target/payload/Voice/NodeDesk.Voice.exe" --self-test
        if ($LASTEXITCODE -ne 0) { throw 'Installed offline voice self-test failed' }
    } finally { Pop-Location }
    $ui = Start-Process -FilePath "$target/nodedesk.exe" -PassThru -WindowStyle Hidden
    Start-Sleep -Seconds 7
    if ($ui.HasExited) { throw "App quit at startup with $($ui.ExitCode)" }
    if (Get-Process -Name 'NodeDesk.Voice' -ErrorAction SilentlyContinue) { throw 'Voice started before consent.' }
    # What the app does for an automatic update, over a running copy.
    # -Wait would also wait for the copy of NodeDesk that the setup file opens.
    $update = Start-Process -FilePath $setup -ArgumentList '/UPDATE','/S','/R' -PassThru -WindowStyle Hidden
    $null = $update.Handle # Keeps the exit code available.
    if (!$update.WaitForExit(180000)) {
        Get-CimInstance Win32_Process | Where-Object { $_.Name -match 'nodedesk|setup' } |
            Format-List Name, ProcessId, ParentProcessId, CommandLine | Out-String | Write-Host
        throw 'The update did not finish within three minutes.'
    }
    if ($update.ExitCode -ne 0) { throw "Update failed with $($update.ExitCode)" }
    if (!$ui.HasExited) { throw 'The update left the old copy running.' }
    $reopened = $null
    for ($i = 0; $i -lt 30 -and !$reopened; $i++) {
        Start-Sleep -Seconds 1
        $reopened = Get-Process -Name nodedesk -ErrorAction SilentlyContinue
    }
    if (!$reopened) { throw 'NodeDesk did not reopen after the update.' }
    if (!(Test-Path -LiteralPath "$target/uninstall.exe" -PathType Leaf)) { throw 'The app cannot tell that it was installed.' }
    $reopened | Stop-Process
    $msi = Start-Process -FilePath "$env:SystemRoot\System32\msiexec.exe" -ArgumentList ('/i "' + $target + '\payload\Sunshine.msi" /qn /norestart') -PassThru -Wait -WindowStyle Hidden
    if ($msi.ExitCode -notin 0,3010) { throw "Host MSI failed with $($msi.ExitCode)" }
    if (!(Test-Path -LiteralPath "$env:ProgramFiles/Sunshine/sunshine.exe")) { throw 'Host executable missing.' }
    Get-Service -Name SunshineService
    Write-Host 'Verified clean install, launch, silent update, controller files, host opt-in boundary and host MSI.'
}
$version = (Get-Content "$app/package.json" -Raw | ConvertFrom-Json).version
if ($version -ne (Get-Content "$tauri/tauri.conf.json" -Raw | ConvertFrom-Json).version) { throw 'Inconsistent package version' }
$version | Set-Content -LiteralPath "$out/VERSION.txt" -Encoding ascii
$hash = (Get-FileHash -LiteralPath $setup).Hash.ToLowerInvariant()
"$hash  NodeDesk-Setup-x64.exe" | Set-Content -LiteralPath "$out/SHA256SUMS.txt" -Encoding ascii
Copy-Item -LiteralPath "$PSScriptRoot/RELEASE.md" -Destination $out -Force
