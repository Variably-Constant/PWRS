# Runs under Pester 6 in pwsh and Windows PowerShell. PWRS_MODULE
# points at the built module folder.
#
# hello's #[feedback] provider, suggest_greeting, is registered with
# PowerShell's subsystem manager when the module first loads in the
# process and removed when it unloads. PowerShell's console asks it after
# a failed command line; these tests ask the way the console does, through
# FeedbackHub.GetFeedback over a runspace whose history holds the line.
# PowerShell 7.4 and 7.5 register and answer it too, and show it only with
# PSFeedbackProvider enabled. Windows PowerShell has no feedback providers.
BeforeDiscovery {
    $desktop = $PSVersionTable.PSEdition -eq 'Desktop'
}

BeforeAll {
    $module = $env:PWRS_MODULE
    if (-not $module) { throw 'PWRS_MODULE is not set' }
    $psd1 = Join-Path $module 'Hello.psd1'
    Import-Module $psd1 -Force -ErrorAction Stop
    . (Join-Path $PSScriptRoot 'Limits.ps1')

    # hello's feedback for one command line, run in a runspace of its own
    # with the line in its history, and that runspace's location. A
    # runspace whose line never ended is left open: closing it would wait
    # on the line.
    function Get-HelloFeedback([string] $Line) {
        $runspace = [runspacefactory]::CreateRunspace()
        $runspace.Open()
        $ps = $null
        try {
            $ps = [powershell]::Create()
            $ps.Runspace = $runspace
            $location = @(Invoke-Bounded ($ps.AddScript('$PWD.Path')) 'the location of a runspace of its own')[0]
            $ps.Commands.Clear()
            $settings = [System.Management.Automation.PSInvocationSettings]::new()
            $settings.AddToHistory = $true
            $null = $ps.AddScript($Line)
            try { $null = Invoke-Bounded $ps "$Line, in a runspace of its own" $settings } catch [System.TimeoutException] { throw } catch { $null = $_ }
            $results = @([System.Management.Automation.Subsystem.Feedback.FeedbackHub]::GetFeedback($runspace, 10000))
            [pscustomobject]@{ Location = $location; Item = @($results | Where-Object Name -EQ 'Hello' | ForEach-Object Item) }
        }
        finally {
            if (-not $ps -or (Test-ShellDone $ps)) { $runspace.Dispose() }
        }
    }
}

Describe 'a #[feedback] provider' -Skip:$desktop {
    It 'is registered as the module loads, under its name and description' {
        $info = [System.Management.Automation.Subsystem.SubsystemManager]::GetSubsystemInfo([System.Management.Automation.Subsystem.SubsystemKind]::FeedbackProvider)
        $hello = @($info.Implementations | Where-Object Name -EQ 'Hello')
        $hello.Count | Should -Be 1
        $hello[0].Description | Should -Be 'Suggests Get-Greeting after a command line about greetings fails'
    }

    It 'answers a command not found with what the context told it' {
        $got = Get-HelloFeedback 'Get-Greetin -Name x'
        $got.Item.Count | Should -Be 1
        $got.Item[0].Header | Should -Be "CommandNotFound ObjectNotFound System.Management.Automation.CommandNotFoundException at $($got.Location)"
        $got.Item[0].RecommendedActions | Should -Be @('Get-Greeting -Name World', 'Get-Help Get-Greeting # after: Get-Greetin -Name x')
        $got.Item[0].Footer | Should -BeLike "*'Get-Greetin'*"
        $got.Item[0].Layout | Should -Be ([System.Management.Automation.Subsystem.Feedback.FeedbackDisplayLayout]::Portrait)
    }

    It 'answers another error with the record''s category and exception' {
        $got = Get-HelloFeedback "Get-Item -LiteralPath './no-greeting-here'"
        $got.Item.Count | Should -Be 1
        $got.Item[0].Header | Should -Be "Error ObjectNotFound System.Management.Automation.ItemNotFoundException at $($got.Location)"
        $got.Item[0].Footer | Should -BeLike '*no-greeting-here*'
    }

    It 'gives nothing when it has nothing to say' {
        (Get-HelloFeedback "Get-Item -LiteralPath './nothing-here'").Item.Count | Should -Be 0
        (Get-HelloFeedback 'Write-Output greeting').Item.Count | Should -Be 0
    }

    It 'is removed as the module unloads' {
        $pwsh = [System.Diagnostics.Process]::GetCurrentProcess().MainModule.FileName
        $script = "Import-Module '$psd1' -ErrorAction Stop; `$kind = [System.Management.Automation.Subsystem.SubsystemKind]::FeedbackProvider; `$count = { @([System.Management.Automation.Subsystem.SubsystemManager]::GetSubsystemInfo(`$kind).Implementations | Where-Object Name -EQ 'Hello').Count }; `"before `$(& `$count)`"; Remove-Module Hello; `"after `$(& `$count)`""
        $lines = @(Invoke-Timed { & $pwsh -NoProfile -NonInteractive -Command ($ChildLimit + $script) } 'a child host importing and removing the module')
        $lines | Should -Be @('before 1', 'after 0')
    }
}
