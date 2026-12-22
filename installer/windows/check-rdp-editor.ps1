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
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr w, IntPtr l);
}
'@
$editor = Start-Process "$env:SystemRoot\System32\mstsc.exe" -ArgumentList ('/edit "{0}"' -f $Profile) -PassThru
try {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $root = [Windows.Automation.AutomationElement]::RootElement
    $owned = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ProcessIdProperty, [int]$editor.Id)
    $all = [Windows.Automation.Condition]::TrueCondition
    function Find-EditorControl([string]$Type, [string]$Label) {
        if ($editor.HasExited) { throw 'Remote Desktop editor exited unexpectedly.' }
        foreach ($window in $root.FindAll([Windows.Automation.TreeScope]::Children, $owned)) {
            foreach ($control in $window.FindAll([Windows.Automation.TreeScope]::Descendants, $all)) {
                $c = $control.Current
                if (!$c.IsOffscreen -and $c.IsEnabled -and $c.ControlType.ProgrammaticName -match "^ControlType\.($Type)$" -and ($c.Name -replace '&','').Trim() -match $Label) {
                    if ($Type -eq 'ComboBox|Edit') {
                        $pattern = $null
                        if (!$control.TryGetCurrentPattern([Windows.Automation.ValuePattern]::Pattern, [ref]$pattern) -or $pattern.Current.Value -ne '192.168.1.55') { continue }
                    }
                    return $control
                }
            }
        }
    }
    function Wait-EditorControl([string]$Type, [string]$Label) {
        do {
            $found = Find-EditorControl $Type $Label
            if ($found) { return $found }
            Start-Sleep -Milliseconds 250
        } while ($clock.Elapsed.TotalSeconds -lt 15)
        Trace-Editor
        throw "Timed out waiting for $Type $Label in the RDP editor."
    }
    function Open-EditorOptions($Button) {
        # Asynchronous BM_CLICK avoids blocking on the modal audio dialog.
        if (($Button.Current.Name -replace '&','').Trim() -notmatch '^(Show Options|Settings(\.{3}|\u2026)?)$') { throw 'Unexpected editor control.' }
        $handle = [IntPtr]$Button.Current.NativeWindowHandle
        if (!$handle -or ![EditorButton]::PostMessage($handle, 0xF5, [IntPtr]::Zero, [IntPtr]::Zero)) { throw 'Could not open options.' }
    }
    Start-Sleep -Seconds 3
    function Trace-Editor {
        Write-Host "Editor running $(!$editor.HasExited)."
        foreach ($window in $root.FindAll([Windows.Automation.TreeScope]::Children, $owned)) {
            Write-Host "Testing editor window $($window.Current.Name)"
            foreach ($control in $window.FindAll([Windows.Automation.TreeScope]::Descendants, $all)) {
                $c = $control.Current
                $text = '-'
                if ($c.ControlType.ProgrammaticName -match 'ComboBox|Edit') {
                    $pattern = $null
                    if ($control.TryGetCurrentPattern([Windows.Automation.ValuePattern]::Pattern, [ref]$pattern)) {
                        $text = "Expected IP $($pattern.Current.Value -eq '192.168.1.55')"
                    }
                }
                Write-Host "$($c.ControlType.ProgrammaticName) $($c.Name) id $($c.AutomationId) off $($c.IsOffscreen) enabled $($c.IsEnabled) $text"
            }
        }
    }
    Trace-Editor
    $null = Wait-EditorControl 'ComboBox|Edit' '.*'
    Write-Host 'The Computer field matches the private test IP.'
    $expand = Find-EditorControl 'Button' '^Show Options$'
    if ($expand) { Open-EditorOptions $expand }
    $tab = Wait-EditorControl 'TabItem' '^Local Resources$'
    $tab.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select()
    $clip = Wait-EditorControl 'CheckBox' '^Clipboard$'
    if ($clip.GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Current.ToggleState -ne [Windows.Automation.ToggleState]::On) {
        throw 'Clipboard redirection is not checked.'
    }
    Write-Host 'Local Resources has Clipboard checked.'
    $settings = Wait-EditorControl 'Button' '^Settings(\.{3}|\u2026)?$'
    Open-EditorOptions $settings
    $mic = Wait-EditorControl 'RadioButton' '^Record from this computer$'
    if (!$mic.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Current.IsSelected) {
        throw 'Record from this computer is not selected.'
    }
    Write-Host 'Remote audio has Record from this computer selected. No connection attempted.'
} finally {
    if (!$editor.HasExited) { $editor.Kill(); $null = $editor.WaitForExit(3000) }
    $editor.Dispose()
}
