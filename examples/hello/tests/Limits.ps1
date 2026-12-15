# Dot-sourced by the hello tests that wait on work running elsewhere: a
# [PowerShell], a job, a task, an event, a wait handle, a condition
# polled or a child host. Each wait ends within its length, at most 60
# seconds, and then fails with a TimeoutException naming what it waited
# for. A [PowerShell] still running after its wait failed is left
# undisposed, since disposing it would wait on that same call;
# Test-ShellDone says whether one can be disposed.

# Runs the commands of $Shell, as Invoke does, and writes their output.
# With $Settings, it runs them as Invoke($null, $Settings) does.
function Invoke-Bounded([powershell] $Shell, [string] $What, [System.Management.Automation.PSInvocationSettings] $Settings) {
    $running = if ($Settings) {
        $none = [System.Management.Automation.PSDataCollection[psobject]]::new()
        $none.Complete()
        $Shell.BeginInvoke($none, $Settings, $null, $null)
    } else {
        $Shell.BeginInvoke()
    }
    Receive-Bounded $Shell $running $What
}

# Ends $Running, a BeginInvoke of $Shell, as EndInvoke does, and writes
# its output.
function Receive-Bounded([powershell] $Shell, [System.IAsyncResult] $Running, [string] $What) {
    if (-not $Running.AsyncWaitHandle.WaitOne(60000)) {
        throw [System.TimeoutException]::new("waited 60 seconds for $What")
    }
    $Shell.EndInvoke($Running)
}

# Stops the pipeline $Shell runs, as Stop does.
function Stop-Bounded([powershell] $Shell, [string] $What) {
    $stopping = $Shell.BeginStop($null, $null)
    if (-not $stopping.AsyncWaitHandle.WaitOne(60000)) {
        throw [System.TimeoutException]::new("waited 60 seconds for $What")
    }
    $Shell.EndStop($stopping)
}

# Whether $Shell runs no pipeline, so that disposing it waits on none.
function Test-ShellDone([powershell] $Shell) {
    $Shell.InvocationStateInfo.State -notin 'Running', 'Stopping'
}

# Stops $Job if it has not ended 60 seconds from now, so that a
# Receive-Job -Wait on it returns, and returns the limit, which
# Assert-JobLimit ends.
function Limit-Job([System.Management.Automation.Job] $Job) {
    $limit = [System.Threading.CancellationTokenSource]::new()
    $null = $limit.Token.Register([Delegate]::CreateDelegate([Action], $Job, 'StopJob'))
    $limit.CancelAfter(60000)
    $limit
}

# Ends a limit Limit-Job set, failing with $What if it stopped the job.
function Assert-JobLimit([System.Threading.CancellationTokenSource] $Limit, [string] $What) {
    $reached = $Limit.IsCancellationRequested
    $Limit.Dispose()
    if ($reached) {
        throw [System.TimeoutException]::new("waited 60 seconds for $What")
    }
}

# Waits up to $Seconds for $Task to finish, faulted or not, and writes it.
function Wait-BoundedTask([System.Threading.Tasks.Task] $Task, [string] $What, [ValidateRange(1, 60)][int] $Seconds = 60) {
    if ([System.Threading.Tasks.Task]::WaitAny([System.Threading.Tasks.Task[]] @($Task), $Seconds * 1000) -lt 0) {
        throw [System.TimeoutException]::new("waited $Seconds seconds for $What")
    }
    $Task
}

# Waits until $Until is true, checking it every $Every milliseconds, and
# fails with $What once $Seconds pass without it.
function Wait-Until([scriptblock] $Until, [ValidateRange(1, 60)][int] $Seconds, [string] $What, [int] $Every = 20) {
    $deadline = [DateTime]::UtcNow.AddSeconds($Seconds)
    while (-not (& $Until)) {
        if ([DateTime]::UtcNow -ge $deadline) {
            throw [System.TimeoutException]::new("waited $Seconds seconds for $What")
        }
        Start-Sleep -Milliseconds $Every
    }
}

# Waits up to $Seconds for $Handle to be set.
function Wait-Handle([System.Threading.WaitHandle] $Handle, [ValidateRange(1, 60)][int] $Seconds, [string] $What) {
    if (-not $Handle.WaitOne([TimeSpan]::FromSeconds($Seconds))) {
        throw [System.TimeoutException]::new("waited $Seconds seconds for $What")
    }
}

# Waits up to $Seconds for every job in $Job to end.
function Wait-BoundedJob([System.Management.Automation.Job[]] $Job, [ValidateRange(1, 60)][int] $Seconds, [string] $What) {
    $null = Wait-Job -Job $Job -Timeout $Seconds
    if (@($Job | Where-Object { $_.JobStateInfo.State -notin 'Completed', 'Failed', 'Stopped' }).Count) {
        throw [System.TimeoutException]::new("waited $Seconds seconds for $What")
    }
}

# Waits up to $Seconds for an event from $SourceIdentifier and writes it.
function Wait-BoundedEvent([string] $SourceIdentifier, [ValidateRange(1, 60)][int] $Seconds, [string] $What) {
    $received = Wait-Event -SourceIdentifier $SourceIdentifier -Timeout $Seconds
    if (-not $received) {
        throw [System.TimeoutException]::new("waited $Seconds seconds for $What")
    }
    $received
}

# Runs $Run and writes what it writes, then fails with $What if that
# took 60 seconds or more, whatever $Run threw. $Run ends its own wait
# by then: a child host through $ChildLimit, ForEach-Object -Parallel
# through -TimeoutSeconds 60.
function Invoke-Timed([scriptblock] $Run, [string] $What) {
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    try {
        & $Run
    } finally {
        if ($clock.Elapsed.TotalSeconds -ge 60) {
            throw [System.TimeoutException]::new("waited 60 seconds for $What")
        }
    }
}

# The first statement of a child host's script: the child kills its own
# process once 60 seconds have passed. It holds no double quote, which
# Windows PowerShell strips from a -Command argument.
$ChildLimit = '$pwrsChildLimit = [System.Threading.CancellationTokenSource]::new(); $null = $pwrsChildLimit.Token.Register([Delegate]::CreateDelegate([Action], [System.Diagnostics.Process]::GetCurrentProcess(), ''Kill'')); $pwrsChildLimit.CancelAfter(60000); '
