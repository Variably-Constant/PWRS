<div align="center">

<img src="https://github.com/Variably-Constant/PWRS/raw/main/assets/pwrs-logo.svg" alt="PWRS logo" width="240"/>

# cargo-pwrs

**The build tool for PWRS: a Rust crate in, a PowerShell module folder out.**

[![crates.io](https://img.shields.io/crates/v/cargo-pwrs?style=flat-square)](https://crates.io/crates/cargo-pwrs)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg?style=flat-square)](https://github.com/Variably-Constant/PWRS/blob/main/LICENSE)
[![PowerShell](https://img.shields.io/badge/PowerShell-7.4%2B%20%7C%205.1-5391FE.svg?style=flat-square)](https://learn.microsoft.com/powershell/)

**[Documentation](https://wiki.variablyconstant.com/pwrs/)** | [Getting started](https://wiki.variablyconstant.com/pwrs/tutorial/Getting-Started/) | [cargo pwrs reference](https://wiki.variablyconstant.com/pwrs/reference/Cargo-Pwrs-Reference/) | [Repository](https://github.com/Variably-Constant/PWRS) | [Changelog](https://github.com/Variably-Constant/PWRS/blob/main/CHANGELOG.md)

`cargo pwrs` turns a crate written with [PoWerRuSt](https://crates.io/crates/PoWerRuSt) into a module folder that `Import-Module` loads in PowerShell 7 from 7.4 on and in Windows PowerShell 5.1. No .NET SDK is installed anywhere: the C# compiler is fetched once into `~/.pwrs/toolchain/` and runs on the runtime pwsh already ships.

</div>

## Quick start

```text
cargo install cargo-pwrs
cargo pwrs new ../greeter
cd ../greeter
cargo pwrs test --release
```

`new` writes a crate with one cmdlet and one Pester test. `test` runs `cargo test`, builds the module into `target/pwrs/Greeter/`, and runs the Pester suite in pwsh and, on Windows, in Windows PowerShell. Then:

```powershell
Import-Module ./target/pwrs/Greeter/Greeter.psd1
Get-GreeterGreeting -Name World
```

## Commands

| Command | What it does |
|---|---|
| `cargo pwrs new <dir>` | scaffolds a crate with one cmdlet and one Pester test |
| `cargo pwrs build` | reads the crate's descriptor, generates the C# shell, compiles it, and writes `target/pwrs/<Module>/`; warns when the library is compiled for CPU extensions beyond its target's baseline |
| `cargo pwrs test` | `cargo test`, then the module's Pester suite in pwsh and, on Windows, in Windows PowerShell, each host's output shown as the suite writes it, then a report of what the suite left unexercised; `--cpu-tiers` runs the suites again under each x86-64 level given |
| `cargo pwrs publish` | `Test-ModuleManifest`, then `Publish-PSResource` to the PowerShell Gallery; `--dry-run` packs without publishing. Refuses a library compiled for CPU extensions the manifest does not declare. Signs the module first when the crate has a signing table. `--folder <dir>` publishes a module folder without building it again, refusing what any of its platforms' builds recorded |
| `cargo pwrs sign` | signs every script and Windows executable of the module with Authenticode, and with `catalog = true` makes a signed catalog; `--folder <dir>` signs a built or merged folder as it is. Works on Windows, Linux, FreeBSD and macOS |
| `cargo pwrs merge <into> <from>...` | joins module folders built on different platforms into one, which `publish --folder` publishes |
| `cargo pwrs toolchain` | fetches or reports the C# toolset |

## The other half

A module is built from two halves that must be the same version: the `PoWerRuSt` crate your code links, and the C# runtime this tool embeds in the module folder. `PoWerRuSt`, `pwrs-sys`, `pwrs-macros`, `pwrs-build`, `pwrs-host` and `cargo-pwrs` are published together at one version. Bumping the crate alone gives a module that refuses to import with `pwrs_module_init failed with status 4`; `cargo install cargo-pwrs --force` is the other half.

## Documentation

- [Getting Started](https://wiki.variablyconstant.com/pwrs/tutorial/Getting-Started/): scaffold, build, test and import a module.
- [cargo pwrs reference](https://wiki.variablyconstant.com/pwrs/reference/Cargo-Pwrs-Reference/): every subcommand and flag, the fetched toolchain, the module folder and its manifest.
- [How To Test A Module](https://wiki.variablyconstant.com/pwrs/how-to/How-To-Test-A-Module/), [How To Publish](https://wiki.variablyconstant.com/pwrs/how-to/How-To-Publish/), [How To Sign A Module](https://wiki.variablyconstant.com/pwrs/how-to/How-To-Sign-A-Module/), [How To Bundle A Module](https://wiki.variablyconstant.com/pwrs/how-to/How-To-Bundle-A-Module/), [How To Ship A Helper Executable](https://wiki.variablyconstant.com/pwrs/how-to/How-To-Ship-A-Helper-Executable/), [How To Use Instruction Sets](https://wiki.variablyconstant.com/pwrs/how-to/How-To-Use-Instruction-Sets/).
- [Environment variables](https://wiki.variablyconstant.com/pwrs/reference/Environment-Variables/), and [How To Fix A Failure](https://wiki.variablyconstant.com/pwrs/how-to/How-To-Fix-A-Failure/) when something goes wrong.

MIT licensed.
