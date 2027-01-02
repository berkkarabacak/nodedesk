# NodeDesk: puts SkyCUA, an AI for the helper, on a computer that you rent by the second at Modal. In PowerShell:
#   irm https://raw.githubusercontent.com/berkkarabacak/nodedesk/main/deploy/skycua/setup.ps1 | iex
# The guide is docs/skycua.md. Everything that it needs on this PC goes into one folder, %LOCALAPPDATA%\NodeDesk-SkyCUA.
# It needs no administrator and changes nothing else. Delete the folder when you are done.
function Install-SkyCua {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor 3072
    $branch = if ($env:NODEDESK_BRANCH) { $env:NODEDESK_BRANCH } else { 'main' }
    $folder = Join-Path $env:LOCALAPPDATA 'NodeDesk-SkyCUA'
    New-Item -ItemType Directory -Force -Path $folder | Out-Null

    # uv gets Python and Modal's program. It comes from Python's own collection, and only this exact file will do.
    $uv = Join-Path $folder 'uv-0.14.0.exe'
    if (-not (Test-Path $uv)) {
        $file = 'https://files.pythonhosted.org/packages/bf/58/06a44d31faa6c149eb8ff52b5f8788a1a7ab49a99600d648c49c96d0f53d/uv-0.14.0-py3-none-win_amd64.whl'
        $sum = 'bf2aa77b0798ddc74520593c4a89f37deca603761eec08a792587a934f42ecb3'
        $packed = Join-Path $folder 'uv.zip'
        Invoke-WebRequest -UseBasicParsing -Uri $file -OutFile $packed
        if ((Get-FileHash -Algorithm SHA256 -Path $packed).Hash -ne $sum) {
            Remove-Item $packed
            throw 'A file did not arrive as it should. Run this again.'
        }
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $zip = [IO.Compression.ZipFile]::OpenRead($packed)
        try {
            $program = $zip.Entries | Where-Object { $_.FullName -like '*/scripts/uv.exe' }
            [IO.Compression.ZipFileExtensions]::ExtractToFile($program, $uv, $true)
        } finally { $zip.Dispose() }
        Remove-Item $packed
    }

    foreach ($file in 'setup.py', 'skycua_modal.py') {
        $from = "https://raw.githubusercontent.com/berkkarabacak/nodedesk/$branch/deploy/skycua/$file"
        Invoke-WebRequest -UseBasicParsing -Uri $from -OutFile (Join-Path $folder $file)
    }

    # Modal's program and its sign-in stay in the folder too.
    $ours = @{
        MODAL_CONFIG_PATH = Join-Path $folder 'modal.toml'; PYTHONUTF8 = '1'
        UV_CACHE_DIR = Join-Path $folder 'cache'; UV_PYTHON_INSTALL_DIR = Join-Path $folder 'python'
    }
    $before = @{}
    foreach ($name in $ours.Keys) {
        $before[$name] = [Environment]::GetEnvironmentVariable($name)
        [Environment]::SetEnvironmentVariable($name, $ours[$name])
    }
    try {
        # What came out after this day is not taken, so that it is the same for everybody.
        & $uv run --no-project --no-config --managed-python --python 3.13 --exclude-newer 2026-12-20 `
            --with modal==1.7.1 (Join-Path $folder 'setup.py')
    } finally {
        foreach ($name in $before.Keys) { [Environment]::SetEnvironmentVariable($name, $before[$name]) }
    }
}
Install-SkyCua
