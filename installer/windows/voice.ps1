# Build the optional offline voice feature into the same per-user Windows setup.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Destination, [switch]$SelfTest)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = (Resolve-Path "$PSScriptRoot/../..").Path
$work = New-Item -ItemType Directory -Path (Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString()))
function Expand-VerifiedVoiceInput([string]$Url, [string]$Name, [string]$Digest) {
    $zip = "$work/$Name.zip"
    Invoke-WebRequest -Uri $Url -OutFile $zip -MaximumRetryCount 3 -RetryIntervalSec 5
    if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne $Digest) { throw "Unexpected SHA256 for $Name" }
    [IO.Compression.ZipFile]::ExtractToDirectory($zip, "$work/$Name")
}
try {
    Expand-VerifiedVoiceInput 'https://files.pythonhosted.org/packages/c0/4c/deb0861f7da9696f8a255f1731bb73e9412cca29c4b3888a3fcb2a930a59/vosk-0.3.45-py3-none-win_amd64.whl' 'runtime' '6994ddc68556c7e5730c3b6f6bad13320e3519b13ce3ed2aa25a86724e7c10ac'
    Expand-VerifiedVoiceInput 'https://alphacephei.com/vosk/models/vosk-model-small-en-us-0.15.zip' 'language' '30f26242c4eb449f948e42cb302dd7a686cb29a3423a8367f99ff41780942498'
    $dest = (New-Item -ItemType Directory -Path $Destination).FullName
    Copy-Item -LiteralPath "$work/language/vosk-model-small-en-us-0.15" -Destination "$dest/model" -Recurse
    Copy-Item -LiteralPath "$PSScriptRoot/Voice-Apache-2.0.txt" -Destination $dest
    foreach ($dll in @('libvosk.dll','libgcc_s_seh-1.dll','libstdc++-6.dll','libwinpthread-1.dll')) {
        Copy-Item -LiteralPath "$work/runtime/vosk/$dll" -Destination $dest
    }
    $fx = "$env:WINDIR/Microsoft.NET/Framework64/v4.0.30319"
    $refs = foreach ($asm in @('WindowsBase','UIAutomationClient','UIAutomationTypes','System.Speech')) {
        $file = Get-ChildItem -Path "$env:WINDIR/Microsoft.NET/assembly/GAC_*/$asm/v4.*/$asm.dll" | Select-Object -First 1
        if (!$file) { throw "Missing Windows framework assembly $asm" }
        "/reference:$($file.FullName)"
    }
    $sources = (Get-ChildItem "$root/apps/desktop/voice/*.cs").FullName
    & "$fx/csc.exe" /nologo /platform:x64 /target:exe /optimize+ /codepage:65001 "/out:$dest/NodeDesk.Voice.exe" /r:System.Web.Extensions.dll /r:System.Windows.Forms.dll /r:System.Drawing.dll @refs @sources
    if ($LASTEXITCODE -ne 0) { throw 'Voice helper compilation failed.' }
    if ($SelfTest) {
        Push-Location $dest
        try {
            & "$dest/NodeDesk.Voice.exe" --self-test
            if ($LASTEXITCODE -ne 0) { throw "Voice self-test failed ($LASTEXITCODE)" }
        } finally { Pop-Location }
    }
} finally { Remove-Item -LiteralPath $work.FullName -Recurse -Force }
