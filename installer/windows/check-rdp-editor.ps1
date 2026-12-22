# Inspect the built-in editor on a clean English-language Windows runner.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Profile)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or $env:RUNNER_OS -ne 'Windows') {
    throw 'Only run on a disposable GitHub-hosted Windows runner.'
}
if ($Profile -notmatch '^[A-Za-z]:\\[^":]+\.rdp$' -or !(Test-Path -LiteralPath $Profile -PathType Leaf)) {
    throw 'Expected an absolute local .rdp test profile.'
}
if (Get-Process mstsc -ErrorAction SilentlyContinue) { throw 'Expected a fresh runner.' }
if ($PSVersionTable.PSEdition -eq 'Core') {
    & "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -STA -File $PSCommandPath -Profile $Profile
    if ($LASTEXITCODE) { throw 'RDP editor validation failed.' }
    return
}

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class EditorButton {
    [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr hwnd, uint msg, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr w, IntPtr l);
}
'@
$editor = Start-Process "$env:SystemRoot\System32\mstsc.exe" -ArgumentList ('/edit "{0}"' -f $Profile) -PassThru
try {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $root = [Windows.Automation.AutomationElement]::RootElement
    $owned = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ProcessIdProperty, [int]$editor.Id)
    $all = [Windows.Automation.Condition]::TrueCondition
    function Get-EditorControls {
        if ($editor.HasExited) { throw 'Remote Desktop editor exited unexpectedly.' }
        foreach ($window in $root.FindAll([Windows.Automation.TreeScope]::Children, $owned)) {
            foreach ($control in $window.FindAll([Windows.Automation.TreeScope]::Descendants, $all)) {
                $c = $control.Current
                if (!$c.IsOffscreen -and $c.NativeWindowHandle) {
                    [PSCustomObject]@{ Handle = [IntPtr]$c.NativeWindowHandle; Id = $c.AutomationId; Label = ($c.Name -replace '&','').Trim(); Class = $c.ClassName }
                }
            }
        }
    }
    function Wait-EditorControl([string]$Label, [string]$Class = '.*', [string]$Id = '.*') {
        do {
            $controls = @(Get-EditorControls)
            foreach ($c in $controls) {
                if ($c.Label -match $Label -and $c.Class -match $Class -and $c.Id -match $Id) { return $c }
            }
            Start-Sleep -Milliseconds 250
        } while ($clock.Elapsed.TotalSeconds -lt 20)
        $controls | Select-Object Class,Id,Label | Format-Table -AutoSize | Out-Host
        throw "Timed out waiting for $Label $Class $Id in the RDP editor."
    }
    # Classic Win32 controls may all report the generic UIA Pane role on Server.
    $null = Wait-EditorControl '^192\.168\.1\.55$' '.*' '^13050$'
    Write-Host 'The Computer field matches the private test IP.'
    $tab = Wait-EditorControl '.*' '^SysTabControl32$' '^5015$'
    # TCM_SETCURFOCUS selects the Local Resources tab in the expanded editor.
    $null = [EditorButton]::SendMessage($tab.Handle,0x1330,[IntPtr]2,[IntPtr]::Zero)
    $clip = Wait-EditorControl '^Clipboard$' '^Button$'
    # BM_GETCHECK reads the value. The test never changes the redirections.
    if ([EditorButton]::SendMessage($clip.Handle,0xF0,[IntPtr]::Zero,[IntPtr]::Zero).ToInt32() -ne 1) {
        throw 'Clipboard redirection is not checked.'
    }
    Write-Host 'Local Resources has Clipboard checked.'
    $settings = Wait-EditorControl '^Settings(\.{3}|\u2026)?$' '^Button$'
    if (![EditorButton]::PostMessage($settings.Handle,0xF5,[IntPtr]::Zero,[IntPtr]::Zero)) {
        throw 'Could not open Remote audio settings.'
    }
    $mic = Wait-EditorControl '^Record from this computer\.?$' '^Button$'
    if ([EditorButton]::SendMessage($mic.Handle,0xF0,[IntPtr]::Zero,[IntPtr]::Zero).ToInt32() -ne 1) {
        throw 'Record from this computer is not selected.'
    }
    Write-Host 'Remote audio has Record from this computer selected. No connection attempted.'
} finally {
    if (!$editor.HasExited) { $editor.Kill(); $null = $editor.WaitForExit(3000) }
    $editor.Dispose()
}
