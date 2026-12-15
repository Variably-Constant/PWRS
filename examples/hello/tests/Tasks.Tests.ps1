# Runs under Pester 6 in pwsh and Windows PowerShell. PWRS_MODULE
# points at the built module folder.
#
# #[psmethods] methods that take a PsTask return a Task, finished by a
# Rust thread with a value, an error or a cancellation; the caller's
# CancellationToken reaches the Rust side as a flag.
BeforeAll {
    $module = $env:PWRS_MODULE
    if (-not $module) { throw 'PWRS_MODULE is not set' }
    Import-Module (Join-Path $module 'Hello.psd1') -Force -ErrorAction Stop
    . (Join-Path $PSScriptRoot 'Limits.ps1')

    # Waits up to 10 seconds for a task that may fault or be canceled, and
    # returns it.
    function Wait-Settled($Task) {
        Wait-BoundedTask $Task 'the task to settle' -Seconds 10
    }
}

Describe 'A method that takes a PsTask' {
    BeforeAll {
        $script:timer = [Hello.Timer]::new()
    }

    It 'returns a Task of its value that a Rust thread completes' {
        $task = $timer.WaitAsync(50)
        $task -is [System.Threading.Tasks.Task[long]] | Should -BeTrue
        $null = Wait-BoundedTask $task 'WaitAsync(50)' -Seconds 10
        $task.Result | Should -Be 50
        $task.Status | Should -Be 'RanToCompletion'
    }

    It 'returns before the work is done' {
        $task = $timer.WaitAsync(2000)
        $task.IsCompleted | Should -BeFalse
        $null = Wait-BoundedTask $task 'WaitAsync(2000)' -Seconds 10
    }

    It 'returns its value through GetAwaiter().GetResult() and from a static' {
        (Wait-BoundedTask ([Hello.Timer]::SumAsync(2, 3)) 'SumAsync(2, 3)').GetAwaiter().GetResult() | Should -Be 5
    }

    It 'ends canceled when the token is canceled while it runs' {
        $source = [System.Threading.CancellationTokenSource]::new()
        $clock = [System.Diagnostics.Stopwatch]::StartNew()
        $task = $timer.WaitAsync(10000, $source.Token)
        $source.Cancel()
        (Wait-Settled $task).Status | Should -Be 'Canceled'
        $clock.ElapsedMilliseconds | Should -BeLessThan 5000
    }

    It 'ends canceled when the token was canceled before the call' {
        $source = [System.Threading.CancellationTokenSource]::new()
        $source.Cancel()
        (Wait-Settled $timer.WaitAsync(10000, $source.Token)).Status | Should -Be 'Canceled'
    }

    It 'faults with the error the module raises' {
        $task = Wait-Settled $timer.WaitAsync(-1)
        $task.Status | Should -Be 'Faulted'
        $task.Exception.InnerException.Message | Should -Match 'HelloWait.*cannot wait -1 ms'
        $task = Wait-Settled ([Hello.Timer]::SumAsync([long]::MaxValue, 1))
        $task.Exception.InnerException.Message | Should -Match 'overflows'
    }

    It 'faults rather than waiting forever when the module drops it unsettled' {
        $task = Wait-Settled $timer.ForgetAsync()
        $task.Status | Should -Be 'Faulted'
        $task.Exception.InnerException.Message | Should -Match 'PwrsTaskDropped'
    }

    It 'returns a Task of no value for PsTask<()>' {
        $task = $timer.PingAsync()
        $task -is [System.Threading.Tasks.Task] | Should -BeTrue
        $null = Wait-BoundedTask $task 'PingAsync' -Seconds 10
        $task.Status | Should -Be 'RanToCompletion'
    }

    It 'returns a Task of a nullable long for a task of an optional i64, completed with the value or with $null' {
        [Hello.Timer].GetMethod('StartedAsync').ReturnType | Should -Be ([System.Threading.Tasks.Task[System.Nullable[long]]])
        $fresh = [Hello.Timer]::new()
        $task = $fresh.StartedAsync()
        $null = Wait-BoundedTask $task 'StartedAsync' -Seconds 10
        $task.Status | Should -Be 'RanToCompletion'
        $null -eq $task.Result | Should -BeTrue
        $null = Wait-BoundedTask ($fresh.WaitAsync(1)) 'WaitAsync(1)' -Seconds 10
        (Wait-BoundedTask ($fresh.StartedAsync()) 'StartedAsync').GetAwaiter().GetResult() | Should -Be 1
    }

    It 'returns a Task of the class for a task of an optional Self, completed with an object or with $null' {
        [Hello.Timer].GetMethod('CopyAsync').ReturnType | Should -Be ([System.Threading.Tasks.Task[Hello.Timer]])
        $fresh = [Hello.Timer]::new()
        $null -eq (Wait-BoundedTask ($fresh.CopyAsync()) 'CopyAsync').GetAwaiter().GetResult() | Should -BeTrue
        $null = Wait-BoundedTask ($fresh.WaitAsync(1)) 'WaitAsync(1)' -Seconds 10
        $copy = (Wait-BoundedTask ($fresh.CopyAsync()) 'CopyAsync').GetAwaiter().GetResult()
        $copy -is [Hello.Timer] | Should -BeTrue
        $copy.Started | Should -Be 1
    }

    It 'declares the Task type and the optional token on the method' {
        $method = [Hello.Timer].GetMethod('WaitAsync')
        $method.ReturnType | Should -Be ([System.Threading.Tasks.Task[long]])
        $token = $method.GetParameters()[-1]
        $token.ParameterType | Should -Be ([System.Threading.CancellationToken])
        $token.IsOptional | Should -BeTrue
    }

    It 'runs the method as a method of the object, once per call' {
        $before = $timer.Started
        $null = Wait-BoundedTask ($timer.WaitAsync(1)) 'WaitAsync(1)' -Seconds 10
        $timer.Started | Should -Be ($before + 1)
    }
}
