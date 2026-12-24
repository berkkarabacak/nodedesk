# Builds libnodedesk.so for phones (arm64-v8a) and virtual phones (x86_64) and
# puts both where the app looks for them. Works with Windows PowerShell 5.1 and
# PowerShell 7. Needs Rust with the MSVC toolchain and the Android SDK with an
# NDK. It finds both by itself:
#
#     powershell -ExecutionPolicy Bypass -File apps/android/core/build.ps1
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# Android 9, the oldest version the app runs on.
$api = 28
$abis = [ordered]@{ 'arm64-v8a' = 'aarch64-linux-android'; 'x86_64' = 'x86_64-linux-android' }

$sdk = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } else { Join-Path $env:LOCALAPPDATA 'Android\Sdk' }
$tools = Get-ChildItem -Path (Join-Path $sdk 'ndk') -Directory -ErrorAction SilentlyContinue |
    Where-Object { $_.Name -match '^\d+\.\d+\.\d+$' } |
    Sort-Object { [version] $_.Name } -Descending |
    ForEach-Object { Join-Path $_.FullName 'toolchains\llvm\prebuilt\windows-x86_64\bin' } |
    Where-Object { Test-Path -LiteralPath (Join-Path $_ 'clang.exe') } |
    Select-Object -First 1
if (!$tools) { throw "There is no Android NDK in $sdk. Install one with the SDK manager." }

$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$repository = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..')).Path
$output = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $PSScriptRoot 'target' }
$libraries = Join-Path $PSScriptRoot '..\app\src\main\jniLibs'

$before = @{}
function Set-BuildVariable([string] $Name, [string] $Value) {
    if (!$before.ContainsKey($Name)) { $before[$Name] = [Environment]::GetEnvironmentVariable($Name) }
    [Environment]::SetEnvironmentVariable($Name, $Value)
}

try {
    if (!$env:RUSTUP_TOOLCHAIN) { Set-BuildVariable 'RUSTUP_TOOLCHAIN' 'stable-x86_64-pc-windows-msvc' }
    foreach ($abi in $abis.Keys) {
        $target = $abis[$abi]
        rustup target add $target
        if ($LASTEXITCODE -ne 0) { throw "Rust cannot build for $target." }

        $name = $target.Replace('-', '_')
        $clang = Join-Path $tools 'clang.exe'
        Set-BuildVariable "CC_$name" $clang
        Set-BuildVariable "CFLAGS_$name" "--target=$target$api"
        Set-BuildVariable "AR_$name" (Join-Path $tools 'llvm-ar.exe')
        Set-BuildVariable "CARGO_TARGET_$($name.ToUpperInvariant())_LINKER" $clang
        # New phones have memory pages of 16 KB. The folders of this PC are nobody's business.
        $flags = "-Clink-arg=--target=$target$api", '-Clink-arg=-Wl,-z,max-page-size=16384',
            "--remap-path-prefix=$cargoHome=cargo", "--remap-path-prefix=$repository=nodedesk"
        Set-BuildVariable 'CARGO_ENCODED_RUSTFLAGS' ($flags -join [char] 0x1f)

        cargo build --release --locked --target $target --manifest-path (Join-Path $PSScriptRoot 'Cargo.toml')
        if ($LASTEXITCODE -ne 0) { throw "The build for $abi failed." }

        $folder = New-Item -ItemType Directory -Force -Path (Join-Path $libraries $abi)
        $built = Join-Path $output "$target\release\libnodedesk.so"
        Copy-Item -LiteralPath $built -Destination $folder.FullName -Force
        $size = [math]::Round((Get-Item -LiteralPath $built).Length / 1MB, 1)
        Write-Host "$abi is ready, $size MB"
    }
} finally {
    foreach ($name in $before.Keys) { [Environment]::SetEnvironmentVariable($name, $before[$name]) }
}
