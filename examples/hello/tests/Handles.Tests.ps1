# Runs under Pester 6 in pwsh and Windows PowerShell. PWRS_MODULE
# points at the built module folder.
#
# One proxy object stands for a whole series. Each stage takes it by
# parameter type, reads it in place through PsProxy and writes a new one,
# so no number exists until a cmdlet reads rows. These check that the
# object passes through commands that only pass it along, that a stage
# leaves its input as it was, that the binder refuses anything else, that
# the object's gate refuses a second entry from the thread already inside
# it, that a stop reaches a worker sending nothing, and that a class
# reporting its native bytes is collected on them.
BeforeAll {
    $module = $env:PWRS_MODULE
    if (-not $module) { throw 'PWRS_MODULE is not set' }
    $script:psd1 = Join-Path $module 'Hello.psd1'
    Import-Module $psd1 -Force -ErrorAction Stop
    . (Join-Path $PSScriptRoot 'Limits.ps1')
}

Describe 'A series taken by type' {
    It 'is one object until a cmdlet writes its numbers' {
        $s = @(New-RustSeries 5 | Add-RustSeriesStep -Scale 2 | Add-RustSeriesStep -Shift 1)
        $s.Count | Should -Be 1
        $s[0].GetType().FullName | Should -Be 'Hello.Series'
        $s[0].Plan -join ', ' | Should -Be 'scale 2, shift 1'
        ($s[0] | Expand-RustSeries) -join ',' | Should -Be '1,3,5,7,9'
    }

    It 'applies its steps in the order they were added' {
        (New-RustSeries 6 | Add-RustSeriesStep -Scale 2 -Above 4 | Expand-RustSeries) -join ',' | Should -Be '6,8,10'
        (New-RustSeries 6 | Add-RustSeriesStep -Above 4 | Add-RustSeriesStep -Scale 2 | Expand-RustSeries) -join ',' | Should -Be '10'
    }

    It 'leaves the series a stage was given as it was' {
        $s = New-RustSeries 3
        $t = $s | Add-RustSeriesStep -Shift 10
        ($s | Expand-RustSeries) -join ',' | Should -Be '0,1,2'
        ($t | Expand-RustSeries) -join ',' | Should -Be '10,11,12'
        @($s.Plan).Count | Should -Be 0
    }

    It 'passes through commands that only pass it along' {
        (New-RustSeries 3 | Where-Object { $true } | ForEach-Object { $_ } | Add-RustSeriesStep -Scale 3 | Expand-RustSeries) -join ',' | Should -Be '0,3,6'
    }

    It 'is taken from a variable, by name and by position' {
        $s = New-RustSeries 4 | Add-RustSeriesStep -Above 1
        (Expand-RustSeries -Series $s) -join ',' | Should -Be '2,3'
        (Measure-RustSeries $s).Sum | Should -Be 5
    }

    It 'reads several series in turn' {
        $a = New-RustSeries 2
        $b = New-RustSeries 2 | Add-RustSeriesStep -Shift 5
        (@($a, $b) | Expand-RustSeries) -join ',' | Should -Be '0,1,5,6'
    }

    It 'totals a million numbers without writing one' {
        $total = New-RustSeries 1000000 | Add-RustSeriesStep -Scale 2 | Measure-RustSeries
        $total.Count | Should -Be 1000000
        $total.Sum | Should -Be 999999000000
    }

    It 'is the only kind of object the binder accepts' {
        { 'text' | Expand-RustSeries -ErrorAction Stop } | Should -Throw -ErrorId 'InputObjectNotBound*'
        { Expand-RustSeries -Series (New-Counter 'c') -ErrorAction Stop } | Should -Throw '*Hello.Series*'
    }

    It 'is refused once disposed' {
        $s = New-RustSeries 3
        $s.Dispose()
        { $s | Expand-RustSeries -ErrorAction Stop } | Should -Throw '*disposed*'
    }
}

Describe 'The gate on a series a cmdlet borrows' {
    It 'lets a property read through from the thread borrowing it shared' {
        $s = New-RustSeries 3 | Add-RustSeriesStep -Scale 2
        Test-RustSeriesHold $s { $s.get_Count() } | Should -Be 'ran: 3'
        Test-RustSeriesHold $s { [string]($null -eq $s.Plan) } | Should -Be 'ran: False'
    }

    It 'refuses a call from the thread borrowing it exclusively' {
        $s = New-RustSeries 3
        Test-RustSeriesHold $s -Exclusive { $s.get_Count() } | Should -BeLike 'refused: *in use by a call already running on this thread*'
    }

    It 'gives a property read from that thread $null under an exclusive borrow, as a read after Dispose' {
        $s = New-RustSeries 3 | Add-RustSeriesStep -Scale 2
        Test-RustSeriesHold $s -Exclusive { [string]($null -eq $s.Plan) } | Should -Be 'ran: True'
    }

    It 'frees a series disposed while borrowed once the borrow ends' {
        $s = New-RustSeries 3
        Test-RustSeriesHold $s { $s.Dispose() } | Should -Be 'ran: '
        $s.IsDisposed | Should -BeTrue
        $x = New-RustSeries 3
        Test-RustSeriesHold $x -Exclusive { $x.Dispose() } | Should -Be 'ran: '
        $x.IsDisposed | Should -BeTrue
    }

    It 'reads as before once the borrow is over' {
        $s = New-RustSeries 3
        Test-RustSeriesHold $s { 'x' } | Should -Be 'ran: x'
        $s.Count | Should -Be 3
    }

    It 'makes a read from another runspace wait until the borrow ends' {
        # The other runspace sets the event once it has borrowed the series
        # and ends the borrow 600 ms later; the read below starts after the
        # event, so it waits.
        $s = New-RustSeries 3
        $inside = New-Object System.Threading.ManualResetEvent($false)
        $ps = [powershell]::Create()
        try {
            $null = $ps.AddScript({
                param($module, $series, $held)
                Import-Module $module -ErrorAction Stop
                Test-RustSeriesHold $series { $null = $held.Set(); Start-Sleep -Milliseconds 600; 'held' }
            }).AddArgument($psd1).AddArgument($s).AddArgument($inside)
            $running = $ps.BeginInvoke()
            Wait-Handle $inside 30 'the other runspace to borrow the series'
            $clock = [Diagnostics.Stopwatch]::StartNew()
            $count = $s.Count
            $clock.Stop()
            $count | Should -Be 3
            $clock.Elapsed.TotalMilliseconds | Should -BeGreaterThan 300
            Receive-Bounded $ps $running 'the other runspace to end its borrow' | Should -Be 'ran: held'
        } finally {
            # The import in that runspace ran the module's import hook, so
            # it is removed there too, as Lifecycle.Tests.ps1 counts. A
            # runspace whose script never ended is left as it is: the
            # removal and the disposal would wait on it.
            if (Test-ShellDone $ps) {
                $ps.Commands.Clear()
                $null = Invoke-Bounded ($ps.AddScript('Remove-Module Hello -Force')) 'Remove-Module in the other runspace'
                $ps.Dispose()
            }
            $inside.Dispose()
        }
    }
}

Describe 'A worker that sends nothing' {
    It 'is let go when the command downstream stops the pipeline' {
        $clock = [Diagnostics.Stopwatch]::StartNew()
        $out = @(Wait-RustSilence 60 | Select-Object -First 1)
        $clock.Stop()
        $out | Should -Be @('started')
        $clock.Elapsed.TotalSeconds | Should -BeLessThan 10
    }

    It 'is let go when the pipeline is stopped' {
        # The output collection is read by count and index: enumerating
        # one that is still open waits for it to close.
        $ps = [powershell]::Create()
        try {
            $null = $ps.AddScript("Import-Module '$psd1' -ErrorAction Stop; Wait-RustSilence 60")
            $out = New-Object 'System.Management.Automation.PSDataCollection[psobject]'
            $null = $ps.BeginInvoke([System.Management.Automation.PSDataCollection[psobject]]$null, $out)
            Wait-Until { $out.Count -gt 0 } 30 'Wait-RustSilence to write started'
            $out.Count | Should -Be 1
            $out[0] | Should -Be 'started'
            $clock = [Diagnostics.Stopwatch]::StartNew()
            Stop-Bounded $ps 'Wait-RustSilence to stop'
            $clock.Stop()
            $clock.Elapsed.TotalSeconds | Should -BeLessThan 10
            $ps.InvocationStateInfo.State | Should -Be 'Stopped'
            $out.Count | Should -Be 1
        } finally {
            # The import in that runspace ran the module's import hook, so
            # it is removed there too, as Lifecycle.Tests.ps1 counts. A
            # runspace whose call never stopped is left as it is: the
            # removal and the disposal would wait on that call.
            if (Test-ShellDone $ps) {
                $ps.Commands.Clear()
                $null = Invoke-Bounded ($ps.AddScript('Remove-Module Hello -Force')) 'Remove-Module in the stopped runspace'
                $ps.Dispose()
            }
        }
    }

    It 'finishes when nothing stops it' {
        @(Wait-RustSilence 1) | Should -Be @('started', 'finished')
    }
}

Describe 'A call parked until the pipeline stops' {
    It 'is woken by the stop waker it registered when the pipeline is stopped' {
        # BeginStop with a deadline, so a waker that never runs fails the
        # test rather than hanging the suite. A runspace whose call never
        # stopped is left undisposed: disposing it would wait on that call.
        $ps = [powershell]::Create()
        $stopped = $false
        try {
            $null = $ps.AddScript("Import-Module '$psd1' -ErrorAction Stop; Wait-RustStop")
            $out = New-Object 'System.Management.Automation.PSDataCollection[psobject]'
            $null = $ps.BeginInvoke([System.Management.Automation.PSDataCollection[psobject]]$null, $out)
            Wait-Until { $out.Count -gt 0 } 30 'Wait-RustStop to write started'
            $out.Count | Should -Be 1
            $out[0] | Should -Be 'started'
            $clock = [Diagnostics.Stopwatch]::StartNew()
            $stop = $ps.BeginStop($null, $null)
            Wait-Handle $stop.AsyncWaitHandle 10 'Wait-RustStop to stop'
            $stopped = $true
            $clock.Stop()
            $ps.EndStop($stop)
            $clock.Elapsed.TotalSeconds | Should -BeLessThan 10
            $ps.InvocationStateInfo.State | Should -Be 'Stopped'
        } finally {
            if ($stopped) {
                $ps.Commands.Clear()
                $null = Invoke-Bounded ($ps.AddScript('Remove-Module Hello -Force')) 'Remove-Module in the stopped runspace'
                $ps.Dispose()
            }
        }
    }
}

Describe 'A proxy that reports its native bytes' {
    BeforeAll {
        # The figure the runtime has reported to the collector for one
        # object, which its core records. The interface is found from the
        # object's own type, since in pwsh each module loads its own runtime.
        function script:Get-Reported($o) {
            $core = $o.GetType().GetInterface('Pwrs.IProxy').GetProperty('PwrsCore').GetValue($o)
            $core.GetType().GetField('_pressure', [Reflection.BindingFlags]'NonPublic,Instance').GetValue($core)
        }
    }

    It 'reports its bytes when made, again after a change in place, and none once freed' {
        $b = New-RustBallast 1
        Get-Reported $b | Should -Be 1048576
        $same = $b | Set-RustBallast -Megabytes 3
        [object]::ReferenceEquals($same.PSObject.BaseObject, $b.PSObject.BaseObject) | Should -BeTrue
        $b.Claimed | Should -Be 3145728
        Get-Reported $b | Should -Be 3145728
        $b.Dispose()
        Get-Reported $b | Should -Be 0
    }

    It 'reports nothing for a class that names no native_bytes' {
        $q = New-RustBallast 5 -Quiet
        Get-Reported $q | Should -Be 0
        $q.Dispose()
    }

    It 'is collected on what it reports, where one that reports nothing waits' {
        # The objects come 20 ms apart: in pwsh, made back to back, they
        # drew one full collection, which freed none of them. Which
        # generation's collection a report brings differs by host, so the
        # count taken is of collections of any generation. A loaded machine
        # can defer the collection the reports bring, or count one that has
        # not yet freed anything, so the reported run goes on making
        # objects for up to 60 seconds until a collection has freed one.
        # It can then have made more than the quiet run, so the two are
        # compared by the share of what each made that is still alive.
        $runs = foreach ($quiet in $false, $true) {
            [GC]::Collect()
            [GC]::WaitForPendingFinalizers()
            [GC]::Collect()
            Start-Sleep -Milliseconds 200
            if ($quiet) { Measure-RustPressure 64 -Megabytes 256 -Interval 20 -Quiet } else { Measure-RustPressure 64 -Megabytes 256 -Interval 20 -Within 60 }
        }
        $reported, $quiet = $runs
        $reported.Made | Should -BeGreaterOrEqual 64
        $reported.Collections | Should -BeGreaterThan 0
        $reported.Alive | Should -BeLessThan $reported.Made
        [double]$quiet.Alive / $quiet.Made | Should -BeGreaterThan ([double]$reported.Alive / $reported.Made)
    }
}
