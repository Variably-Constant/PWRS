<div align="center">

<img src="https://github.com/Variably-Constant/PWRS/raw/main/assets/pwrs-logo.svg" alt="PWRS logo" width="300"/>

# PWRS (PoWerRuSt)

**Rust bindings for PowerShell binary modules, in the spirit of PyO3.**

[![crates.io](https://img.shields.io/crates/v/PoWerRuSt?style=flat-square)](https://crates.io/crates/PoWerRuSt)
[![docs.rs](https://img.shields.io/docsrs/PoWerRuSt?style=flat-square)](https://docs.rs/PoWerRuSt)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg?style=flat-square)](https://github.com/Variably-Constant/PWRS/blob/main/LICENSE)
[![PowerShell](https://img.shields.io/badge/PowerShell-7.4%2B%20%7C%205.1-5391FE.svg?style=flat-square)](https://learn.microsoft.com/powershell/)
[![.NET](https://img.shields.io/badge/.NET-8%2B-512BD4.svg?style=flat-square)](https://dotnet.microsoft.com/)

**[Documentation](https://wiki.variablyconstant.com/pwrs/)** | [Getting started](https://wiki.variablyconstant.com/pwrs/tutorial/Getting-Started/) | [API reference](https://docs.rs/PoWerRuSt) | [Repository](https://github.com/Variably-Constant/PWRS) | [Changelog](https://github.com/Variably-Constant/PWRS/blob/main/CHANGELOG.md)

A cmdlet is a Rust struct and its fields are the parameters, converted and validated by PowerShell's own binder before your code runs. `cargo pwrs build` turns the crate into a module folder `Import-Module` loads in PowerShell 7 from 7.4 on and in Windows PowerShell 5.1. No .NET SDK is installed anywhere: the C# compiler is fetched once and runs on the runtime pwsh already ships.

</div>

## Features

- A cmdlet is a Rust struct, and PowerShell's own binder converts, validates and completes its `#[param]` fields.
- [Port an existing Rust crate](https://wiki.variablyconstant.com/pwrs/how-to/How-To-Port-A-Crate/) without changing it: the repository's `examples/toml` makes the toml crate into `ConvertFrom-Toml` and `ConvertTo-Toml`.
- [Output classes, enums, completers, dynamic parameters and providers](https://wiki.variablyconstant.com/pwrs/reference/Attribute-Reference/), generated from Rust and reflected over like any SDK module.
- [Rust work runs as a PowerShell job](https://wiki.variablyconstant.com/pwrs/how-to/How-To-Run-Work-As-A-Job/) that `Get-Job`, `Receive-Job` and `Stop-Job` work on, and a cmdlet can take `-AsJob`.
- [Transactions](https://wiki.variablyconstant.com/pwrs/how-to/How-To-Write-A-Cmdlet/#transactions): a cmdlet or a provider enlists Rust work in the current transaction, in Windows PowerShell 5.1.
- [Wrap another command](https://wiki.variablyconstant.com/pwrs/how-to/How-To-Write-A-Cmdlet/#wrap-another-command), stepping it record by record as a C# wrapper does, or declare a cmdlet as a proxy of another command.
- One native call per phase, and [zero-copy borrows](https://wiki.variablyconstant.com/pwrs/how-to/How-To-Call-DotNet-From-Rust/) of managed arrays in both directions.
- [Each value has its own CLR type](https://wiki.variablyconstant.com/pwrs/reference/Conversions-Reference/): an `i32` arrives as a `System.Int32`, not a widened `Int64`.
- Writing to a stream off the pipeline thread is a compile error, since `Pipeline<'ps>` is `!Send`.
- [Reload a rebuilt module in a live session](https://wiki.variablyconstant.com/pwrs/how-to/How-To-Reload-A-Module/), on both hosts.
- [PowerShell 7.4 and later, and Windows PowerShell 5.1](https://wiki.variablyconstant.com/pwrs/explanation/Two-Hosts/), from one build on any machine, with no .NET SDK installed.
- [Hand-written C#](https://wiki.variablyconstant.com/pwrs/how-to/How-To-Add-Hybrid-CSharp/) under `src/csharp/` compiles into the same shell assembly.
- [Authenticode signing](https://wiki.variablyconstant.com/pwrs/how-to/How-To-Sign-A-Module/) of every script and Windows executable, with a catalog, on Windows, Linux, FreeBSD or macOS.
- `cargo pwrs build | test | publish | sign | new | merge | toolchain`, with Pester in both hosts, and [`PWRS_TRACE`](https://wiki.variablyconstant.com/pwrs/how-to/How-To-Trace-A-Module/) for both sides' counters in a running module and every process `cargo pwrs` starts.

### Beyond PyO3

PyO3 has no counterpart for these, for the reasons [PWRS and PyO3](https://wiki.variablyconstant.com/pwrs/explanation/Pwrs-And-PyO3/#what-pwrs-does-that-pyo3-has-no-counterpart-for) gives:

- [Classes deriving from .NET classes, such as `System.IO.Stream`, or implementing .NET interfaces](https://wiki.variablyconstant.com/pwrs/how-to/How-To-Return-Objects/#a-net-base-class-and-net-interfaces), each member a Rust method, out, ref and generic ones included and the rest stubbed, so a `StreamReader` reads a Rust stream and a `Dictionary` copies a Rust `IDictionary`.
- [.NET events on Rust classes](https://wiki.variablyconstant.com/pwrs/how-to/How-To-Raise-And-Handle-Object-Events/): a class raises its own events and its interfaces', `INotifyPropertyChanged` included, from any thread, and Rust handles any .NET object's events in the order raised.
- [Instruction sets](https://wiki.variablyconstant.com/pwrs/how-to/How-To-Use-Instruction-Sets/): `#[pwrs::tiered]` compiles one body per x86-64 level and AArch64 feature tier and runs the copy the CPU supports, and `pwrs::simd`'s kernels give their scalar form's bits at every tier. The `arm-neon` feature gives them NEON bodies on 32-bit ARM. A library compiled for more than the CPU offers refuses to import, naming what it lacks.

## Quick start

Install the build command, then scaffold a module:

```text
cargo install cargo-pwrs
cargo pwrs new ../greeter
```

crates.io already has an unrelated crate named `pwrs`, so the package is registered as `PoWerRuSt` and the library is still named `pwrs`. The scaffold writes the dependency for you; a crate adding it by hand writes:

```toml
[dependencies]
pwrs = { package = "PoWerRuSt", version = "1.1.0" }
```

The crate and `cargo-pwrs` must be the same version: a module is built from the crate your code links and the C# runtime `cargo-pwrs` embeds in the module folder. Updating the crate without the tool gives a module that fails to import with `pwrs_module_init failed with status 4`, and `cargo install cargo-pwrs --force` updates the tool.

The scaffold writes a crate with one cmdlet and a Pester suite of two tests:

```rust
use pwrs::prelude::*;

/// Says hello.
///
/// # Examples
/// Get-GreeterGreeting -Name World
/// 'Ada', 'Bob' | Get-GreeterGreeting
#[cmdlet(verb = "Get", noun = "GreeterGreeting", output = ["System.String"])]
#[derive(Default)]
pub struct GetGreeting {
    /// Who to greet.
    #[param(mandatory, position = 0, value_from_pipeline)]
    pub name: String,
}

impl Cmdlet for GetGreeting {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(format!("Hello, {}!", self.name))
    }
}

pwrs::export_module! {
    name: "Greeter",
    cmdlets: [GetGreeting],
}
```

Build it, test it, import it:

```text
cargo pwrs build --release     # target/pwrs/Greeter/, importable in both hosts
cargo pwrs test --release      # cargo test, then tests/*.Tests.ps1 under Pester in pwsh and, on Windows, powershell.exe
```

```powershell
Import-Module ./target/pwrs/Greeter/Greeter.psd1
'World', 'pwrs' | Get-GreeterGreeting
Get-Help Get-GreeterGreeting -Examples
```

The doc comment becomes the help text and the `# Examples` lines become `Get-Help` examples.

## Documentation

The [documentation site](https://wiki.variablyconstant.com/pwrs/) has every page; these are the ones most readers start from.

- **Tutorials:** [ten chapters](https://wiki.variablyconstant.com/pwrs/#tutorial) that build one module from [Getting Started](https://wiki.variablyconstant.com/pwrs/tutorial/Getting-Started/) to [Shipping](https://wiki.variablyconstant.com/pwrs/tutorial/Shipping/); the [Hello Tour](https://wiki.variablyconstant.com/pwrs/reference/Hello-Tour/) goes through the example module command by command.
- **How-to guides:** [write a cmdlet](https://wiki.variablyconstant.com/pwrs/how-to/How-To-Write-A-Cmdlet/), [return objects](https://wiki.variablyconstant.com/pwrs/how-to/How-To-Return-Objects/), [write a provider](https://wiki.variablyconstant.com/pwrs/how-to/How-To-Write-A-Provider/), [add completers and dynamic parameters](https://wiki.variablyconstant.com/pwrs/how-to/How-To-Add-Completers-And-Dynamic-Parameters/), [call .NET from Rust](https://wiki.variablyconstant.com/pwrs/how-to/How-To-Call-DotNet-From-Rust/), [use threads](https://wiki.variablyconstant.com/pwrs/how-to/How-To-Use-Threads/), [test a module](https://wiki.variablyconstant.com/pwrs/how-to/How-To-Test-A-Module/), [publish](https://wiki.variablyconstant.com/pwrs/how-to/How-To-Publish/), [fix a failure](https://wiki.variablyconstant.com/pwrs/how-to/How-To-Fix-A-Failure/), and [the rest](https://wiki.variablyconstant.com/pwrs/#how-to).
- **Explanation:** [Why PWRS](https://wiki.variablyconstant.com/pwrs/explanation/Why-Pwrs/), [The Bridge](https://wiki.variablyconstant.com/pwrs/explanation/The-Bridge/), [Two Hosts](https://wiki.variablyconstant.com/pwrs/explanation/Two-Hosts/), [PWRS and PyO3](https://wiki.variablyconstant.com/pwrs/explanation/Pwrs-And-PyO3/).
- **Reference:** [attributes](https://wiki.variablyconstant.com/pwrs/reference/Attribute-Reference/), [conversions](https://wiki.variablyconstant.com/pwrs/reference/Conversions-Reference/), [the `Pipeline` API](https://wiki.variablyconstant.com/pwrs/reference/Pipeline-Reference/), [`cargo pwrs`](https://wiki.variablyconstant.com/pwrs/reference/Cargo-Pwrs-Reference/), [environment variables](https://wiki.variablyconstant.com/pwrs/reference/Environment-Variables/), [the ABI](https://wiki.variablyconstant.com/pwrs/reference/ABI-Reference/), [benchmarks](https://wiki.variablyconstant.com/pwrs/reference/Benchmarks/).

## The crates

| Crate | What it is |
|---|---|
| `PoWerRuSt` | this crate: the API a module's code uses, imported as `pwrs` |
| [`cargo-pwrs`](https://crates.io/crates/cargo-pwrs) | the build tool: scaffold, build, test, publish, merge |
| [`pwrs-macros`](https://crates.io/crates/pwrs-macros) | the attribute macros, re-exported here |
| [`pwrs-sys`](https://crates.io/crates/pwrs-sys) | the C ABI contract, re-exported here as `pwrs::sys` |
| [`pwrs-build`](https://crates.io/crates/pwrs-build) | the C# compiler toolchain `cargo-pwrs` builds with |
| [`pwrs-host`](https://crates.io/crates/pwrs-host) | PowerShell 7 inside a Rust program: the installed pwsh found, its runtime started in the process, an assembly's entry points bound |

All six are published together at one version.

## Platforms

Windows x64 in PowerShell 7.4 and later and in Windows PowerShell 5.1, and Linux x64, FreeBSD x64 and macOS arm64 in PowerShell 7.4 and later, each with every suite of the repository passing; [`docs/PLATFORMS.md`](https://github.com/Variably-Constant/PWRS/blob/main/docs/PLATFORMS.md) records the runs. A module needs Rust 1.89 or later, edition 2024.

## License

MIT. See [LICENSE](https://github.com/Variably-Constant/PWRS/blob/main/LICENSE).
