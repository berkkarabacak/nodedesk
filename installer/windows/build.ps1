# Builds the Windows setup file. Run it on 64-bit Windows in a Git checkout,
# after npm ci in apps/desktop.
#
# -SmokeTest also installs NodeDesk, starts, updates and removes it. Only the
# build servers of GitHub may do that, because they are thrown away afterwards.
[CmdletBinding()]
param([switch] $SmokeTest)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if ([Environment]::OSVersion.Platform -ne 'Win32NT' -or $env:PROCESSOR_ARCHITECTURE -ne 'AMD64') {
    throw 'Build the setup file on 64-bit Windows.'
}
if ($SmokeTest -and ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted')) {
    throw 'The installation test only runs on a build server of GitHub.'
}
$root = (Resolve-Path "$PSScriptRoot/../..").Path
$app = "$root/apps/desktop"
$tauri = "$app/src-tauri"
$stage = "$tauri/payload"
$out = "$PSScriptRoot/dist"
$setup = "$out/NodeDesk-Setup-x64.exe"

function Test-Installation {
    $target = "$env:LOCALAPPDATA/NodeDesk"
    $log = "$env:LOCALAPPDATA/dev.nodedesk.app/logs/nodedesk.log"
    $run = 'HKCU:/Software/Microsoft/Windows/CurrentVersion/Run'
    function Install {
        # -Wait would also wait for NodeDesk, which keeps running.
        $process = Start-Process -FilePath $setup -ArgumentList '/S' -PassThru
        $null = $process.Handle
        if (!$process.WaitForExit(300000) -or $process.ExitCode -ne 0) { throw 'The setup did not finish.' }
    }
    function Wait-Until([string] $What, [scriptblock] $Test) {
        for ($i = 0; $i -lt 60; $i++) { if (& $Test) { return }; Start-Sleep -Seconds 1 }
        throw "This did not happen within a minute: $What"
    }
    if (Test-Path -LiteralPath $target) { throw 'NodeDesk is already installed here.' }

    Install
    foreach ($file in @('nodedesk.exe', 'payload/LICENSE', 'payload/THIRD_PARTY_NOTICES.md', 'payload/LIBRARIES.txt', 'payload/SOURCES.txt', 'payload/nodedesk-admin.exe', 'payload/nodedesk-guard.exe',
        'payload/Voice/NodeDesk.Voice.exe', 'payload/Voice/libvosk.dll', 'payload/Voice/model/am/final.mdl', 'payload/Voice/Voice-Apache-2.0.txt',
        'payload/Speech/nodedesk-speech.exe', 'payload/Speech/languages.tzf', 'payload/Speech/voices.onnx', 'payload/Cable/readme.txt')) {
        if (!(Test-Path -LiteralPath "$target/$file" -PathType Leaf)) { throw "$file is missing after the installation." }
    }
    Push-Location "$target/payload/Voice"
    try { & ./NodeDesk.Voice.exe --self-test } finally { Pop-Location }
    if ($LASTEXITCODE -ne 0) { throw 'Voice control does not work after the installation.' }
    $null = cmd.exe /c "`"$target\payload\Speech\nodedesk-speech.exe`" en < NUL"
    if ($LASTEXITCODE -ne 0) { throw 'Turning speech into text does not work after the installation.' }

    $first = Start-Process -FilePath "$target/nodedesk.exe" -PassThru
    Wait-Until 'NodeDesk is online' { (Test-Path -LiteralPath $log) -and (Select-String -LiteralPath $log -Pattern '  Online$' -Quiet) }
    if ($first.HasExited) { throw 'NodeDesk ended by itself.' }
    if (Get-Process -Name 'NodeDesk.Voice' -ErrorAction SilentlyContinue) { throw 'Voice control must wait until a person starts it.' }
    if ((Get-ItemProperty $run).NodeDesk -ne "`"$((Get-Item "$target/nodedesk.exe").FullName)`" --background") { throw 'NodeDesk would not start with Windows.' }
    if (!(Start-Process -FilePath "$target/nodedesk.exe" -PassThru).WaitForExit(20000)) { throw 'NodeDesk runs twice.' }

    # An update closes NodeDesk, removes the files of older versions and opens it again.
    $null = New-Item -ItemType Directory -Path "$target/payload/Old"
    Copy-Item -LiteralPath "$env:SystemRoot/System32/PING.EXE" -Destination "$target/payload/Old"
    $helper = Start-Process -FilePath "$target/payload/Old/PING.EXE" -ArgumentList '-n 600 127.0.0.1' -PassThru -WindowStyle Hidden
    Install
    if (!$first.HasExited -or !$helper.HasExited) { throw 'The update did not close NodeDesk.' }
    if (Test-Path -LiteralPath "$target/payload/Old") { throw 'The update left files of the older version.' }
    Wait-Until 'NodeDesk is back after the update' { Get-Process -Name nodedesk -ErrorAction SilentlyContinue }

    # The part for programs that run as administrator: Windows starts it, it answers, and it goes with NodeDesk.
    $admin = "$env:ProgramFiles/NodeDesk Admin"
    $person = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
    $change = Start-Process -FilePath "$target/payload/nodedesk-admin.exe" -ArgumentList "on $person" -PassThru -Wait
    if ($change.ExitCode -ne 0) { throw "Turning on the part with more rights ended with $($change.ExitCode)." }
    Push-Location "$root/crates/admin"
    try { cargo run --locked --release --example door } finally { Pop-Location }
    if ($LASTEXITCODE -ne 0) { throw 'The part with more rights does not answer.' }

    Start-Process -FilePath "$target/uninstall.exe" -ArgumentList '/S /DELETEAPPDATA'
    Wait-Until 'NodeDesk is removed' { !(Test-Path -LiteralPath $target) -and !(Test-Path -LiteralPath (Split-Path (Split-Path $log))) }
    if ((Get-Item $run).GetValue('NodeDesk')) { throw 'NodeDesk would still start with Windows.' }
    if (Test-Path -LiteralPath $admin) { throw 'The part with more rights is still there.' }
    if (Get-ScheduledTask -TaskName 'NodeDesk Admin*' -ErrorAction SilentlyContinue) { throw 'The task of the part with more rights is still there.' }
    Write-Host 'Installed, started, updated and removed NodeDesk.'
}

$version = (Get-Content "$app/package.json" -Raw | ConvertFrom-Json).version
if ($version -ne (Get-Content "$tauri/tauri.conf.json" -Raw | ConvertFrom-Json).version) { throw 'package.json and tauri.conf.json have different versions.' }
# With CARGO_TARGET_DIR the new file is somewhere else. An older one here must not be taken for it.
$built = "$tauri/target/release/bundle/nsis/NodeDesk_${version}_x64-setup.exe"
if (Test-Path -LiteralPath $built) { Remove-Item -LiteralPath $built -Force }
$commit = git -C $root rev-parse HEAD
if ($LASTEXITCODE -ne 0) { throw 'Build from a Git checkout.' }
if (Test-Path -LiteralPath $stage) { throw "Another build runs or was interrupted. Delete this folder first: $stage" }
$null = New-Item -ItemType Directory -Path $stage
$null = New-Item -ItemType Directory -Path $out -Force
try {
    & "$PSScriptRoot/voice.ps1" -Destination "$stage/Voice"
    & "$PSScriptRoot/speech.ps1" -Stage $stage
    Copy-Item -LiteralPath "$root/LICENSE", "$root/LICENSE-EXCEPTION.md", "$root/THIRD_PARTY_NOTICES.md", "$PSScriptRoot/SOURCES.txt" -Destination $stage
    Add-Content -LiteralPath "$stage/SOURCES.txt" -Encoding ascii -Value "https://github.com/berkkarabacak/nodedesk/tree/$commit"
    Push-Location "$root/crates/admin"
    try { cargo build --locked --release --target-dir "$root/crates/admin/target" } finally { Pop-Location }
    if ($LASTEXITCODE -ne 0) { throw 'The part for programs that run as administrator could not be built.' }
    Copy-Item -LiteralPath "$root/crates/admin/target/release/nodedesk-admin.exe" -Destination $stage
    Push-Location "$root/crates/guard"
    try { cargo build --locked --release --target-dir "$root/crates/admin/target" } finally { Pop-Location }
    if ($LASTEXITCODE -ne 0) { throw 'The part for the lock screen could not be built.' }
    Copy-Item -LiteralPath "$root/crates/admin/target/release/nodedesk-guard.exe" -Destination $stage
    node "$root/installer/licences.mjs" windows "$stage/LIBRARIES.txt"
    if ($LASTEXITCODE -ne 0) { throw 'The licences of the libraries could not be collected.' }
    Push-Location $app
    try { npm.cmd run tauri build -- --bundles nsis --config "$PSScriptRoot/bundle.json" } finally { Pop-Location }
    if ($LASTEXITCODE -ne 0) { throw 'The build failed.' }
} finally { Remove-Item -LiteralPath $stage -Recurse -Force }
Copy-Item -LiteralPath $built -Destination $setup -Force

# Smaller means that something for speech is missing, larger that something came along that does not belong there.
$size = (Get-Item -LiteralPath $setup).Length
if ($size -lt 75MB -or $size -gt 100MB) { throw "The setup file has an unexpected size of $size bytes." }
if ($SmokeTest) { Test-Installation }

$version | Set-Content -LiteralPath "$out/VERSION.txt" -Encoding ascii
"$((Get-FileHash -LiteralPath $setup).Hash.ToLowerInvariant())  NodeDesk-Setup-x64.exe" | Set-Content -LiteralPath "$out/SHA256SUMS.txt" -Encoding ascii
Copy-Item -LiteralPath "$PSScriptRoot/RELEASE.md" -Destination $out -Force
