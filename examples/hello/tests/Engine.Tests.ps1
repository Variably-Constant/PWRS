# Runs under Pester 6 in pwsh and Windows PowerShell. PWRS_MODULE
# points at the built module folder.
#
# Get-RustEngine writes what pwrs::engine reports, which must be what
# $PSVersionTable and the runtime say: PowerShell's version without a
# prerelease label, Windows PowerShell's third part being its build, the
# edition, and the version of the .NET under it.
#
# Wait-RustDebugAttach listens through PsEvents::on_debug_attach for
# Debug-Runspace to attach to its runspace, which PowerShell 7.7 announces
# with the engine event PowerShell.OnDebugAttach and records in the
# runspace's IsRemoteDebuggerAttached. The test runs it in a runspace of
# its own and attaches Debug-Runspace from another, as PowerShell's own
# test of the event does. Before 7.7 it listens for nothing.
BeforeAll {
    $module = $env:PWRS_MODULE
    if (-not $module) { throw 'PWRS_MODULE is not set' }
    $psd1 = Join-Path $module 'Hello.psd1'
    Import-Module $psd1 -Force -ErrorAction Stop
    . (Join-Path $PSScriptRoot 'Limits.ps1')
    $version = $PSVersionTable.PSVersion
    $has77 = $version.Major -gt 7 -or ($version.Major -eq 7 -and $version.Minor -ge 7)
}

Describe 'pwrs::engine' {
    It 'reports the version and edition $PSVersionTable shows and the version of the .NET under it' {
        $core = $PSVersionTable.PSEdition -eq 'Core'
        $third = if ($core) { $version.Patch } else { $version.Build }
        $dotnet = if ($core) { [Environment]::Version } else { [version](([System.Runtime.InteropServices.RuntimeInformation]::FrameworkDescription -split ' ')[-1]) }
        $engine = Get-RustEngine
        $engine.Version | Should -Be ('{0}.{1}.{2}' -f $version.Major, $version.Minor, $third)
        $engine.Edition | Should -Be $PSVersionTable.PSEdition
        $engine.DotNet | Should -Be ('{0}.{1}.{2}' -f $dotnet.Major, $dotnet.Minor, [Math]::Max(0, $dotnet.Build))
        $engine.AtLeast77 | Should -Be $has77
    }
}

Describe 'a debugger attaching through Debug-Runspace' {
    # The module's callback takes the event, so the runtime puts it back in
    # the runspace's queue for Get-Event and Wait-Event, as PowerShell
    # queues an event nothing takes; with a Register-EngineEvent -Action
    # beside it, the action takes it and nothing is queued.
    It 'runs the attach callback, which debugger_attached agrees with, from PowerShell 7.7 on, and listens for nothing before (an action beside it: <Action>)' -TestCases @(
        @{ Action = $false; Queued = 1 }
        @{ Action = $true; Queued = 0 }
    ) {
        param($Action, $Queued)
        $target = [PowerShell]::Create()
        $debugger = [PowerShell]::Create()
        try {
            $register = if ($Action) { "`$null = Register-EngineEvent -SourceIdentifier PowerShell.OnDebugAttach -Action { `$global:AttachSeen = `$true }; " } else { '' }
            $null = $target.AddScript("Import-Module '$psd1' -ErrorAction Stop; $register Wait-RustDebugAttach -Milliseconds 15000; @(Get-Event -SourceIdentifier PowerShell.OnDebugAttach -ErrorAction Ignore).Count")
            $in = [System.Management.Automation.PSDataCollection[psobject]]::new()
            $in.Complete()
            $out = [System.Management.Automation.PSDataCollection[psobject]]::new()
            $running = $target.BeginInvoke($in, $out)
            Wait-Until { $out.Count -gt 0 -or $running.IsCompleted } 30 'Wait-RustDebugAttach to write or end'
            if ($has77) {
                "$($out[0])" | Should -Be 'subscribed'
                $null = $debugger.AddCommand('Debug-Runspace').AddParameter('Id', $target.Runspace.Id)
                $attaching = $debugger.BeginInvoke()
            }
            Wait-Handle $running.AsyncWaitHandle 30 'Wait-RustDebugAttach to end'
            $null = $target.EndInvoke($running)
            $result = $out[$out.Count - 2]
            $queuedHere = $out[$out.Count - 1]
            if ($has77) {
                $out.Count | Should -Be 3
                $queuedHere | Should -Be $Queued
                $result.Subscribed | Should -BeTrue
                $result.Attached | Should -BeTrue
                $result.Before | Should -BeFalse
                $result.During | Should -BeTrue
                $target.Runspace.IsRemoteDebuggerAttached | Should -BeTrue
                Stop-Bounded $debugger 'Debug-Runspace to stop'
                $stopped = { $debugger.EndInvoke($attaching) } | Should -Throw -PassThru
                $stopped.FullyQualifiedErrorId | Should -Be 'PipelineStoppedException'
                $target.Runspace.IsRemoteDebuggerAttached | Should -BeFalse
            }
            else {
                $out.Count | Should -Be 2
                $queuedHere | Should -Be 0
                $result.Subscribed | Should -BeFalse
                $result.Attached | Should -BeFalse
                $result.Before | Should -BeNullOrEmpty
                $result.During | Should -BeNullOrEmpty
            }
        }
        finally {
            # A [PowerShell] whose call never ended is left undisposed:
            # disposing it would wait on that call.
            if (Test-ShellDone $debugger) { $debugger.Dispose() }
            if (Test-ShellDone $target) { $target.Dispose() }
        }
    }
}
