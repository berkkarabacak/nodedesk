# Builds the virtual screen: the driver, and a list of its files that is not signed yet. Each PC signs the list itself,
# see crates/guard.
#
# $Kit is a folder with the unpacked packages Microsoft.Windows.WDK.x64, Microsoft.Windows.SDK.CPP and
# Microsoft.Windows.SDK.CPP.x64 from nuget.org, each in a folder with its name in small letters.
[CmdletBinding()]
param([Parameter(Mandatory)] [string] $Kit, [Parameter(Mandatory)] [string] $Destination)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$version = '10.0.28000.0'
$wdk = "$Kit/microsoft.windows.wdk.x64/c"
$sdk = "$Kit/microsoft.windows.sdk.cpp/c"
$libs = "$Kit/microsoft.windows.sdk.cpp.x64/c"
$studio = & "${env:ProgramFiles(x86)}/Microsoft Visual Studio/Installer/vswhere.exe" -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -latest -property installationPath
if (!$studio) { throw 'The C++ compiler of Visual Studio is missing.' }
$tools = (Get-ChildItem -LiteralPath "$studio/VC/Tools/MSVC" -Directory | Sort-Object Name | Select-Object -Last 1).FullName
$work = New-Item -ItemType Directory -Force -Path "$Destination/work"
$include = @("$wdk/Include/wdf/umdf/2.25", "$wdk/Include/$version/um/iddcx/1.4", "$wdk/Include/$version/um", "$wdk/Include/$version/shared", "$tools/include", "$sdk/Include/$version/um",
    "$sdk/Include/$version/shared", "$sdk/Include/$version/ucrt", "$sdk/Include/$version/winrt")
$lib = @("$wdk/Lib/wdf/umdf/x64/2.25", "$wdk/Lib/$version/um/x64/iddcx/1.4", "$wdk/Lib/$version/um/x64", "$libs/um/x64", "$libs/ucrt/x64", "$tools/lib/x64")
$words = @('/nologo', '/std:c++17', '/W4', '/WX', '/wd4324', '/wd4471', '/O1', '/GS', '/guard:cf', '/EHsc', '/MT', '/Zi', '/DUNICODE', '/D_UNICODE', '/DNDEBUG', '/D_WIN64', '/D_AMD64_', '/DAMD64',
    '/DUMDF_VERSION_MAJOR=2', '/DUMDF_VERSION_MINOR=25', '/DIDDCX_VERSION_MAJOR=1', '/DIDDCX_VERSION_MINOR=4', '/DUMDF_DRIVER',
    '/D_WIN32_WINNT=0x0A00', '/DWINVER=0x0A00', '/DNTDDI_VERSION=0x0A000007')
$words += $include | ForEach-Object { '/external:I'; $_ }
$words += @('/external:W0', '/experimental:external', "$PSScriptRoot/screen.cpp", "/Fo$work/screen.obj", "/Fd$work/screen.pdb", '/LD', "/Fe$work/nodedesk-screen.dll",
    '/link', '/NOLOGO', '/DEBUG', '/OPT:REF', '/OPT:ICF', '/GUARD:CF', '/DYNAMICBASE', '/HIGHENTROPYVA', '/NXCOMPAT', '/PDBALTPATH:%_PDB%', '/SUBSYSTEM:WINDOWS,10.00')
$words += $lib | ForEach-Object { "/LIBPATH:$_" }
$words += @('WdfDriverStubUm.lib', 'IddCxStub.lib', 'ntdll.lib', 'mincore.lib', 'd3d11.lib', 'dxgi.lib', 'avrt.lib')
& "$tools/bin/Hostx64/x64/cl.exe" @words
if ($LASTEXITCODE -ne 0) { throw 'The driver could not be built.' }
Copy-Item -LiteralPath "$work/nodedesk-screen.dll" -Destination $Destination -Force
# So that Windows and the tests notice every change: what the driver was made from, and the driver.
$utf8 = [Text.UTF8Encoding]::new($false)
$source = [IO.File]::ReadAllText("$PSScriptRoot/screen.cpp").Replace("`r", '')
$source = [BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash($utf8.GetBytes($source))).Replace('-', '').ToLowerInvariant()
$library = (Get-FileHash -LiteralPath "$Destination/nodedesk-screen.dll").Hash.ToLowerInvariant()
$about = [IO.File]::ReadAllText("$PSScriptRoot/nodedesk-screen.inf").Replace("`r", '') + "`n; screen.cpp $source`n; nodedesk-screen.dll $library`n"
[IO.File]::WriteAllText((Join-Path (Resolve-Path $Destination) 'nodedesk-screen.inf'), $about, $utf8)
Remove-Item -LiteralPath $work -Recurse -Force
Remove-Item -LiteralPath "$Destination/nodedesk-screen.cat" -ErrorAction SilentlyContinue
& "$wdk/bin/$version/x86/Inf2Cat.exe" "/driver:$((Resolve-Path $Destination).Path)" '/os:10_X64,10_VB_X64,10_NI_X64,10_GE_X64' /uselocaltime
if ($LASTEXITCODE -ne 0) { throw 'The list of the files could not be made.' }
& "$wdk/tools/$version/x64/infverif.exe" /w "$Destination/nodedesk-screen.inf"
