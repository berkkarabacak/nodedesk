# Puts the parts together that let a PC hear a phone: the program that turns
# speech into text with its two models, and the virtual sound cable.
#
# NODEDESK_DOWNLOADS can name a folder with files that were loaded before.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Stage)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = (Resolve-Path "$PSScriptRoot/../..").Path
$work = New-Item -ItemType Directory -Path (Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString()))
Add-Type -AssemblyName System.IO.Compression.FileSystem
function Get-Verified([string]$Url, [string]$Digest) {
    $name = Split-Path $Url -Leaf
    if ($env:NODEDESK_DOWNLOADS -and (Test-Path -LiteralPath "$env:NODEDESK_DOWNLOADS/$name")) {
        Copy-Item -LiteralPath "$env:NODEDESK_DOWNLOADS/$name" -Destination $work
    } else {
        curl.exe --fail --location --silent --show-error --retry 3 --output "$work/$name" $Url
        if ($LASTEXITCODE -ne 0) { throw "Could not download $Url" }
    }
    if ((Get-FileHash -LiteralPath "$work/$name" -Algorithm SHA256).Hash -ne $Digest) { throw "Unexpected SHA256 for $name" }
    "$work/$name"
}
function Expand-Model([string]$From, [string]$To) {
    $in = [IO.File]::OpenRead($From)
    try {
        $out = [IO.File]::Create($To)
        try { (New-Object IO.Compression.GZipStream $in, ([IO.Compression.CompressionMode]::Decompress)).CopyTo($out) } finally { $out.Dispose() }
    } finally { $in.Dispose() }
}
try {
    $speech = (New-Item -ItemType Directory -Path "$Stage/Speech").FullName
    $models = 'https://github.com/dkaraush/tinyasr/raw/39021c5372df3d311c9968583c60331e03ab097b/models'
    Expand-Model (Get-Verified "$models/en-es-it-pt.tzf.gz" '7f2dcfcf16abd076769291aff538afa48ae08697c1ec69b90c7b9896f28b2e20') "$speech/languages.tzf"
    Expand-Model (Get-Verified "$models/silero_vad.onnx.gz" '4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13') "$speech/voices.onnx"
    Push-Location "$root/crates/speech"
    try { cargo build --locked --release --target-dir "$root/crates/speech/target" } finally { Pop-Location }
    if ($LASTEXITCODE -ne 0) { throw 'The program that turns speech into text could not be built.' }
    Copy-Item -LiteralPath "$root/crates/speech/target/release/nodedesk-speech.exe" -Destination $speech
    # Nobody says anything, so it only gets ready. It compares both models itself.
    # PowerShell itself would not even start it without somebody at a console.
    $said = @(cmd.exe /c "`"$speech\nodedesk-speech.exe`" en < NUL")
    if ($LASTEXITCODE -ne 0 -or $said -notcontains '+') { throw "Turning speech into text does not work ($LASTEXITCODE)." }

    # Its licence wants the pack to stay as it is.
    $pack = Get-Verified 'https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack46.zip' 'bc44e8974191a5a2427d6c979e2dab08dbb09925f3f435dfa2f0ba3e45b6eb90' # names-ok: where the cable comes from
    [IO.Compression.ZipFile]::ExtractToDirectory($pack, "$Stage/Cable")
    foreach ($file in Get-ChildItem -LiteralPath "$Stage/Cable" -File | Where-Object Extension -in '.exe', '.cat') {
        if ((Get-AuthenticodeSignature -LiteralPath $file.FullName).Status -ne 'Valid') { throw "$($file.Name) is not signed any more." }
    }
} finally { Remove-Item -LiteralPath $work.FullName -Recurse -Force }
