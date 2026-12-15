---
title: How To Add A Feedback Provider
weight: 4
---

Suggestions PowerShell shows after a command line fails, from a Rust function. Source: `crates/pwrs/src/feedback.rs`, `crates/pwrs-macros/src/completers.rs` (`expand_feedback`), `crates/pwrs/src/runtime.rs` (`feedback_invoke`), and `crates/cargo-pwrs/dotnet/Pwrs.Runtime/FeedbackBase.cs` and `NativeModule.cs`.

## A provider

```rust,ignore
use pwrs::prelude::*;

#[feedback(name = "Hello", trigger = "error", description = "Suggests Get-Greeting after a command line about greetings fails")]
pub fn suggest_greeting(ctx: &FeedbackContext) -> PsResult<Option<Feedback>> {
    let Some(error) = &ctx.last_error else {
        return Ok(None);
    };
    if !ctx.command_line.to_ascii_lowercase().contains("greet") {
        return Ok(None);
    }
    let actions = vec!["Get-Greeting -Name World".to_string()];
    Ok(Some(Feedback::new(format!("{:?}: {}", ctx.trigger, error.id), actions).with_footer(error.message.clone())))
}

pwrs::export_module! {
    name: "Hello",
    cmdlets: [GetGreeting],
    feedback: [suggest_greeting],
}
```

The function becomes a unit struct, which `export_module!` lists under `feedback`, after `transforms` and before `dynamic_params`. `name` is what PowerShell shows above the feedback, and `description` defaults to it. `trigger` names the command lines the provider is asked about, any of these separated by commas:

- `error`, the default: a command line that failed. PowerShell counts a command that does not exist as an error, so this includes the next.
- `command_not_found`: a command line that named a command that does not exist.
- `success`: a command line that succeeded.

## What it is told and what it shows

A `FeedbackContext` is plain data read from PowerShell's own context:

| Field | Holds |
|---|---|
| `trigger` | `FeedbackTrigger::Success`, `CommandNotFound` or `Error`: what ended the command line |
| `command_line` | the command line as it was typed |
| `location` | the current location, as `$PWD` shows it |
| `last_error` | `None` after a success, else a `FeedbackError`: the record's `id` (its `FullyQualifiedErrorId`), its `category`, its exception's `message` and its exception's type name in `exception_type` |

A `Feedback` is a `header`, the `actions` it suggests, each a command or a step, an optional `footer`, and a `layout`. `Feedback::new(header, actions)` lays the actions out one per line, `.landscape()` side by side, and `.with_footer(text)` adds the footer. `Ok(None)` shows nothing. PowerShell drops a provider that fails, as it drops a compiled provider that throws, so an `Err` shows nothing too.

## When PowerShell asks

The module registers its providers with PowerShell's subsystem manager when it first loads in the process, and removes them when the last import in the process is removed. A provider's id is fixed by the module's name and its own, so every build and every process registers the same one. A registration PowerShell refuses is written as an error of the import, which goes ahead.

After a command line ends, PowerShell asks every provider whose trigger matches at once, each on a thread of its own pool, and waits up to a second for them. So a provider reads only its context, touches no pipeline and answers quickly. Its `Ok(Some(..))` is shown below the command line's output.

PowerShell 7.6 and later show the feedback. PowerShell 7.4 and 7.5 have feedback providers as the experimental feature `PSFeedbackProvider`, off by default, and show it once `Enable-ExperimentalFeature PSFeedbackProvider` has been run and the session started again. Windows PowerShell has no feedback providers, so there the module imports without them.

In pwsh 7.4.22, 7.5.13, 7.6.10 and 7.7.0 alike, a provider registered and `FeedbackHub` returned its feedback, with `PSFeedbackProvider` off in the two releases that have it. The 7.4 console asks `FeedbackHub` only with the feature on, and 7.6's always asks.

## Testing it

PowerShell's console asks through `FeedbackHub.GetFeedback`, over a runspace whose history holds the command line. A test asks the same way, as hello's `Feedback.Tests.ps1` does:

```powershell
$runspace = [runspacefactory]::CreateRunspace()
$runspace.Open()
$ps = [powershell]::Create()
$ps.Runspace = $runspace
$settings = [System.Management.Automation.PSInvocationSettings]::new()
$settings.AddToHistory = $true
$null = $ps.AddScript('Get-Greetin -Name x')
try { $null = $ps.Invoke($null, $settings) } catch { $null = $_ }
[System.Management.Automation.Subsystem.Feedback.FeedbackHub]::GetFeedback($runspace, 10000) |
    Where-Object Name -EQ 'Hello' | ForEach-Object Item
```

The test checks the header, the actions, the footer and the layout for a missing command and for another error. It checks that a line the provider has nothing to say about gives nothing, and in a child pwsh that `Remove-Module` removes the provider.
