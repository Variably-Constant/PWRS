---
title: How To Fix A Failure
weight: 22
---

What each failure means, keyed by the text you see. Every message
below is quoted as it is printed, by PWRS, by PowerShell or by the
system underneath.

## The crate and `cargo-pwrs` at different versions

**This is the one to check first.** `PoWerRuSt`, `pwrs-sys`,
`pwrs-macros`, `pwrs-build`, `pwrs-host` and `cargo-pwrs` are published
together at one version, and a module is built from two halves that both have
to be that version: the crate your code links, and the C# runtime
`cargo-pwrs` embeds in the module folder. Updating the crate without
the tool gives a module that does not import.

```text
pwrs_module_init failed with status 4 (runtime ABI 1)
```

The module needs more host vtable entries than the runtime it was
built with provides. You updated the `PoWerRuSt` crate and built with
an older `cargo-pwrs`. Update the tool:

```text
cargo install cargo-pwrs --force
```

The module checks the table's `version` and `size` header at
`pwrs_module_init`, before it uses any entry, so an old runtime is
caught there rather than by a call through a slot that is not there.
The reverse pairing, an older crate with a newer tool, works: the
table only grows.

```text
descriptor ABI 2 is not supported by this cargo-pwrs
```

The same mismatch at build time rather than import time, which happens
only when the ABI version itself changes, not when the table only
grows: the crate writes a descriptor the tool cannot read. Update the
tool.

## Two modules in one Windows PowerShell session

```text
Exception calling "ReloadNative" with "0" argument(s): "The type initializer for 'Pwrs.Modules.Gamma.PwrsModule' threw an exception."
```

Seen only in Windows PowerShell 5.1, only on the second of two PWRS
modules imported into one session, and only when that module declares
classes or enums. It means one of the two was built by `cargo-pwrs`
0.1.8 or earlier and the other by 0.2.0 or later. The first import
works and goes on working. The second is refused. A second module that
declares neither imports and runs beside either.

Windows PowerShell has one load context per process, so the first
module's `Pwrs.Runtime` is used by every PWRS module imported after it,
and a module's shell registers its classes and enums with the runtime
it gets. The message the engine prints names only the type
initializer. The cause underneath it is a
`System.MissingMethodException` naming the runtime member that
registration calls: `Pwrs.Factories.Register(UInt32, Func<IntPtr, Object>)`
for a module built by `cargo-pwrs` 0.1.8 or earlier meeting a 0.2.0
runtime, and `Pwrs.NativeModule.get_Factories()` the other way round.

A module that declares lifecycle hooks, built by `cargo-pwrs` 0.8.0, is
refused the same way after a module built by 0.7.0 or earlier,
whatever else either declares. Its import hook calls a runtime method
the earlier runtime does not have:

```text
Method not found: 'Void Pwrs.NativeModule.Imported()'.
```

In the other order both modules import and run. This was measured with
hello and a module built against PoWerRuSt 0.7.0, in Windows PowerShell
5.1.26100.9711.

A module with a proxy class that names a `base`, built by `cargo-pwrs`
0.8.0, is refused the same way after a module built by 0.7.0 or
earlier. The class implements `Pwrs.IProxy`, which the earlier runtime
does not have:

```text
Could not load type 'Pwrs.IProxy' from assembly 'Pwrs.Runtime, Version=0.0.0.0, Culture=neutral, PublicKeyToken=null'.
```

In the other order both modules import, and the class works. This was
measured with a module built against PoWerRuSt 0.7.0 and a module with
one class deriving from `System.Exception` and no lifecycle hooks, in
Windows PowerShell 5.1.26100.9711.

A class that names only `implements` derives from `Pwrs.ProxyBase`,
which the earlier runtime has with the same members, so its module,
built by 0.8.0, imports and works in either order beside one built by
0.7.0. This was measured the same way with
a module of two such classes: an `IComparer` that `[Array]::Sort`
called, and an `IEnumerable` that `foreach` enumerated.

A module built against a `PoWerRuSt` after 0.8.0 is refused after a
module built by 0.8.0 or earlier, whatever either declares. Its shell
declares a job source adapter, a class deriving from
`Pwrs.RustJobSourceAdapter`, which the earlier runtime does not have, so
the shell's types fail to load:

```text
Could not load type 'Pwrs.RustJobSourceAdapter' from assembly 'Pwrs.Runtime, Version=0.0.0.0, Culture=neutral, PublicKeyToken=null'.
```

A module it bundles is refused too: the import warns that it goes on
without that module, quoting the same message, and then fails. This was
measured with hello and a module built against `PoWerRuSt` 0.3.0, in
Windows PowerShell 5.1.26100.9711. The runtime of 0.8.0 lacks the same
class.

The other order fails too. The session's runtime is then the newer
module's, whose `RustCmdlet` names its abstract members `PwrsCmdletId`
and `PwrsNative`, while an older shell implements `CmdletId` and
`Module`. So the older module's cmdlets fail to load:

```text
TypeLoadException: Method 'get_PwrsCmdletId' in type '<cmdlet class>' from assembly '<module>.Shell.<mark>, Version=0.0.0.0, Culture=neutral, PublicKeyToken=null' does not have an implementation.
```

This was measured with the same two modules imported the other way
round, and seen with a module built by `cargo-pwrs` 0.7.0.

A module built against `PoWerRuSt` 1.1.0 is refused after a module built
against 1.0.0, whatever either declares. The session's runtime is then
the earlier module's, whose host table is shorter than the one the later
module was built for, so the later module's library refuses it:

```text
pwrs_module_init failed with status 4 (runtime ABI 1)
```

A module it bundles is refused too: the import warns that it goes on
without that module, quoting the same message, and then fails. The module
imported first goes on working. In the other order both modules import
and run, since a runtime's table only grows. This was measured with hello
and memfs, each built against both versions, in Windows PowerShell
5.1.26100.9711.

A module built against the version after 1.1.0 is refused after one built
against 1.1.0 in the same way, since its table gains two more entries. A
module with a provider first writes that each provider's
`InitializeDefaultDrives` failed. This was measured with hello and memfs
in Windows PowerShell 5.1.26100.9818, and in the other order, and in pwsh
7.7.0 in every order, both modules imported and ran.

Rebuild both modules with the same `cargo-pwrs`. PowerShell 7 gives each
module a load context and a runtime of its own, so there two modules
built by different versions import side by side. Both editions were
measured in every order of a 0.1.8 and a 0.2.0 module, one of the two
declaring classes and an enum and the other neither, on Windows
PowerShell 5.1.26100.9444 and pwsh 7.6.6.

## An event raised from a thread of the module's

```text
PSInvalidOperationException: There is no Runspace available to run scripts in this thread. You can provide one in the DefaultRunspace property of the System.Management.Automation.Runspaces.Runspace type. The script block you attempted to invoke was:  param($s, $e) $null = $e
```

The error a raise returns when a script block handler, one a script
added with `add_<Event>`, runs on a thread the module started. A script
block runs only on the thread of a runspace, so a handler of an event
raised from any other thread fails there, and `PsThis::raise` returns
its exception. Handle such an event with `Register-ObjectEvent`, which
queues it for `Wait-Event` and `Get-Event` from any thread, or raise it
from the call itself, which delivers it on the calling thread once the
call returns. Measured with hello's `Hello.Draft`, whose `Tick` raises
from a thread of its own, in pwsh 7.6.9 and Windows PowerShell 5.1.

## A module that loads everywhere but the snap's pwsh

```text
Exception calling "ReloadNative" with "0" argument(s): "The type initializer for 'Pwrs.Modules.MyModule.PwrsModule' threw an exception."
```

On Linux, under a pwsh installed as a snap, the same message can come
from the native library itself. The snap's pwsh runs on the glibc of
the snap's base, 2.35 for core22, so a library built on a host whose
glibc is newer, and which uses a symbol from it, does not load. The
cause is three exceptions down, and running the module type's
initializer again from script brings it back, here for a module named
`MyModule`:

```powershell
$shell = [AppDomain]::CurrentDomain.GetAssemblies() | Where-Object { $_.GetName().Name -like 'MyModule.Shell.*' }
[System.Runtime.CompilerServices.RuntimeHelpers]::RunClassConstructor($shell.GetType('Pwrs.Modules.MyModule.PwrsModule', $true).TypeHandle)
```

```text
System.DllNotFoundException: .../runtimes/linux-x64/native/libmymodule.so could not be loaded: Unable to load shared library ... /snap/core22/current/lib/x86_64-linux-gnu/libc.so.6: version `GLIBC_2.39' not found
```

`objdump -T` on the library lists the glibc versions it needs. The
same library loads under a pwsh that runs on the host's own
libraries, such as Microsoft's tarball install. Measured on Ubuntu
24.04, whose glibc is 2.39, with the powershell snap's pwsh 7.6.5, two
of this repository's examples fail this way. `examples/tls`'s library
needs `GLIBC_2.38` for `__isoc23_sscanf` and `__isoc23_strtol`:
aws-lc's C code calls `sscanf` and `strtol`, and glibc 2.38's headers
send those calls to the `__isoc23_` versions for C compiled with
`_GNU_SOURCE`. `examples/hello`'s needs `GLIBC_2.39` for `pidfd_spawnp`
and `pidfd_getpid`, which the Rust standard library links for starting
a process, as hello's helper cmdlets do. calc, memfs, file-facts and
toml need nothing past `GLIBC_2.34`, which both provide.

To load under the snap's pwsh, build the library against the older
glibc. [cargo-zigbuild](https://github.com/rust-cross/cargo-zigbuild)
links through zig against the glibc whose version follows the target
triple, and `cargo pwrs` passes such a triple to it:

```text
cargo install cargo-zigbuild --locked
cargo pwrs test --release --target x86_64-unknown-linux-gnu.2.35
```

with [zig](https://ziglang.org/download/) on `PATH`. The package's
`[[bin]]` helpers build for the same triple. On the same VM, with zig
0.16.0 and cargo-zigbuild 0.23.4, every example's library and hello's
helper built this way need nothing past `GLIBC_2.34`. Under the snap's
pwsh 7.6.9, tls passed 4 of 4, hello 638 of 638, memfs 90 of 90,
file-facts 27 of 27 and toml 22 of 22.

## Import fails

```text
pwrs native library hello.dll for win-x64 not found under ...
```

The native library for this platform is missing from the module
folder. `cargo pwrs build` writes it to
`runtimes/<rid>/native/`, one per platform; a folder built on one
machine and copied to another has only that machine's. Build on
the target, or join the folders with `cargo pwrs merge`.

```text
C:\Modules\MyModule\runtimes\win-x64\native\mymodule.dll could not be loaded: Windows error 126 (The specified module could not be found). It imports opengl32.dll, which is not on this process's DLL search path.
```

The library is in the module folder, but Windows would not load it, and
the rest of the message says why. With error 126, a DLL the library
imports, or one imported by a DLL it imports, is in none of the folders
this process searches: Windows Server Core has no `opengl32.dll`, for
one. Install what provides the DLL, or link the library so that it loads
the DLL only when it first calls into it (`/DELAYLOAD`, with
`delayimp.lib`) and does without it when it is missing. An API set the
message says this version of Windows does not implement is a part of
Windows that the edition leaves out. With error 193 the message names
the machine the library is built for, or the DLL among its imports that
is not a DLL or is built for another machine, against the machine this
process runs.

Which folders are searched depends on the host. Windows PowerShell and
a pwsh installed from its MSI or zip search the folders on `PATH`; a
pwsh installed from its MSIX package, as the Microsoft Store installs
it, runs as a packaged app and searches only its own folder, the system
folder and folders the process adds.
Neither searches the module folder, since the library loads from a copy
staged outside it. A message that names a file which exists "in a
folder this process does not search for DLLs" is this case: put the DLL
in a folder the host searches, or delay-load it.

On Linux, FreeBSD and macOS the message is `<library> could not be
loaded:` followed by the runtime's text, which ends with the dynamic
linker's and names the file it could not find.

```text
System.EntryPointNotFoundException: pwrs_cmdlet_create
```

The library was found but is not a pwrs module, or was built from a
crate with no `export_module!`. Every export in
[ABI Reference](ABI-Reference.md) is required except
`pwrs_module_lifecycle`, `pwrs_transform_invoke`, `pwrs_validate_invoke`,
`pwrs_proxy_bytes` and the three CPU-check exports, which are optional;
a missing one names
itself.

```text
Hello needs PowerShell 7.4 or later: its PowerShell 7 half is built against .NET 8, and this is PowerShell 7.3.9 on .NET 7.0.20.
```

The host is a PowerShell 7 older than 7.4. A module's PowerShell 7
half is compiled against .NET 8's reference pack and the
`System.Management.Automation` 7.4 reference, and a host loads it only
when it has at least those versions. When the loader cannot be
reached on such a host, the module's script reports this in place of
the missing-type error. Run it in PowerShell 7.4 or later, or in
Windows PowerShell 5.1.

```text
Unable to find type [Pwrs.Bootstrap.Loader].
Could not load file or assembly 'System.Diagnostics.Process, Version=9.0.0.0'
```

A module built by cargo-pwrs 0.2.0 or earlier compiled its PowerShell 7
half against the pwsh that built it, so it references that pwsh's .NET
and does not load on an older one. Measured by a consumer: a module
built on pwsh 7.6.6 failed with the first message on 7.5.11, 7.4.20 and
FreeBSD's 7.5.5, and one built on FreeBSD's 7.5.5 failed with the
second on 7.4.20. The cargo-pwrs in this repository compiles that half
against .NET 8 on every machine, so rebuilding the module with it
removes both.

```text
hello.dll was compiled for instruction-set extensions it cannot use here: this CPU does not offer avx512f, avx512bw, ...
```

The native library was compiled for extensions this CPU lacks, usually
by `-C target-cpu=native` in `RUSTFLAGS` or in a cargo config on the
machine that built it. Loading it anyway would end the session at the
first such instruction, so the runtime checks the CPU before running
any of the library's code and refuses the import instead. `cargo pwrs build`
warned about it at the time. Build with
`RUSTFLAGS='-C target-cpu=x86-64'` for a module that loads on any
x86-64 CPU; a module that uses wide instructions selects them at run
time, as [How To Use Instruction Sets](How-To-Use-Instruction-Sets.md)
shows.

The same message with `PWRS_CPU_MAX=<level> withholds ...` means the
variable is set in this process and caps what the module may use below
what it was compiled for. The variable is for testing a module's lower
tiers; unset it, or build the module at the baseline.

```text
libhello.so was compiled for AArch64 features it cannot use here: this CPU does not offer sve, sve2
```

On AArch64 the runtime reads which features beyond the target's
baseline the CPU has from the operating system, and refuses the same way. A message saying that `Windows has no way
to report` or `macOS has no way to report` some features means that
system cannot report them at all, so the runtime cannot confirm the CPU
has them; a build for the target's baseline never needs one. Build with
`RUSTFLAGS='-C target-cpu=generic'`, or `apple-m1` on macOS, for a module
that loads on any machine its target runs on; `cargo pwrs build` names
the right one when it warns.

```text
Collection was modified; enumeration operation may not execute.
```

The import ran in a runspace of a `RunspacePool` while another runspace
of the same pool imported a module, this one or any other, whose
manifest names a format or types file. A pool's runspaces share one
`InitialSessionState`, and `Import-Module` adds such a module's files to
that object's lists and walks the lists without the lock that guards
the additions. It does so before the module's own script runs, so no
module can guard against it. Every PWRS module with an output class
names a format file, so it meets this as any other module does.
hello's cold-import suite met it once on FreeBSD. On Windows in pwsh
7.6.6, eight runspaces each imported twelve plain script modules with
no PWRS in them. They met it in 6 of 10 fresh hosts when the runspaces
came from one pool. They met it in none of 10 when each runspace had a
session state of its own, or when the pool imported the modules through
its `InitialSessionState`.

Import the modules through the pool's `InitialSessionState` instead.
The pool imports them into each runspace as it opens it, and opens its
runspaces one at a time, so a pool whose scripts import nothing
themselves does not meet the race:

```powershell
$iss = [System.Management.Automation.Runspaces.InitialSessionState]::CreateDefault()
$iss.ImportPSModule('C:\Modules\Hello\Hello.psd1')
$pool = [System.Management.Automation.Runspaces.RunspaceFactory]::CreateRunspacePool(1, 8, $iss, $Host)
$pool.Open()
```

Runspaces made one by one with `RunspaceFactory.CreateRunspace()` each
have a session state of their own and share no such list; hello's
cold-import test imports from eight of those at once.

## Building fails

```text
cannot run pwsh: ...
```

`cargo pwrs` needs pwsh to fetch the C# compiler and to run it, since
the compiler runs inside the pwsh process. Install PowerShell 7, or
point `PWRS_PWSH` at the executable if it is not on `PATH`.

```text
neither PWRS_HOME, USERPROFILE nor HOME is set; cannot place the toolchain
no bincore/csc.dll under ...
```

The C# compiler is fetched once into `~/.pwrs/toolchain/` and run on
the runtime pwsh already ships; no .NET SDK is involved. Set
`PWRS_HOME` to say where it goes, and `PWRS_TOOLSET` to pin a
different `Microsoft.Net.Compilers.Toolset` version. Each version
gets its own tree, so switching neither refetches nor mixes two
compilers.

```text
[package.metadata.pwrs] references names System.Text.Json, which is in neither Microsoft.WindowsDesktop.App.Ref 8.0.31 nor the .NET Framework 4.7.2 reference assemblies
```

`references` takes Windows desktop assemblies, by the file name each
has in those two packages. The refusal is a name in neither package,
usually a misspelling or an assembly already in .NET 8's own pack. For `Bitmap`, `Font` and `Icon` name `System.Drawing.Common`,
the assembly pwsh has them in. The Windows PowerShell half has .NET
Framework's `System.Drawing` already. See
[How To Add Hybrid C#](How-To-Add-Hybrid-CSharp.md#windows-forms-wpf-and-other-desktop-assemblies).

```text
cargo-pwrs: namesake_probe::recurrence::Segment and namesake_probe::grammar::Segment are both declared as Probe.Segment; PowerShell allows one type per name, compared without regard to case, so give one of them another name
cargo-pwrs: namesake_probe::grammar::Segment is declared as Probe.Segment, which export_module! lists for namesake_probe::recurrence::Segment; PowerShell allows one type per name, compared without regard to case, so give one of them another name
cargo-pwrs: namesake_probe::recurrence::Segment and namesake_probe::grammar::Segment are both declared as Probe.Segment, and export_module! lists neither; PowerShell allows one type per name, compared without regard to case, so give one of them another name
```

Two types have the same `#[psclass(name = ...)]` or `#[psenum(name = ...)]`
name, compared without regard to case as PowerShell compares type names.
The first message shows when `export_module!` lists both, the second when
it lists one and the library writes the other, and the third when it
lists neither and the library writes both. Every class whose values the
library can write leaves a record in it, which the build reads.
Rename one; the messages name both by their Rust paths. A class the
library writes that `export_module!` does not list, under a name of its
own, is a warning instead,
`pwrs: <path> is declared as <name> and export_module! does not list it, so writing one fails with PwrsUnknownClass`;
list it.

## A rebuild does not take effect

The running session goes on using the library it loaded. `cargo pwrs build`
writes to the module folder, and the next `Import-Module -Force`
stages a fresh copy and takes it over; see
[How To Reload A Module](How-To-Reload-A-Module.md). Each load maps a
staged copy, never the built file, so the build can write its path
while a session has the module loaded, even on Windows, which locks a
file while it is mapped. A proxy made before the reload refuses calls,
instead of running them against the new library.

## A cmdlet fails at run time

```text
<your message>
```

A cmdlet's `Err(PsError)` is an ordinary non-terminating error: the
engine applies `-ErrorAction`, and `-ErrorVariable` collects the
record. `.terminating()` raises it through `ThrowTerminatingError`
instead. Nothing about this is special to PWRS.

A Rust panic reaches PowerShell as a terminating error with the panic
message, and the module still works afterward. PWRS catches it before
it leaves Rust, because a panic unwinding into .NET is undefined
behavior. If you see a panic message as a PowerShell error, the fix is
in your Rust, not in PWRS.

```text
MethodInvocationException: Exception calling "ReadLine" with "0" argument(s):
"PowerShell is in NonInteractive mode. Read and Prompt functionality is not available."
```

The host cannot prompt. `ps.host_ui()` uses `$Host.UI`, and a host
started with `-NonInteractive` refuses; the error arrives as a
`Pwrs.PwrsException` with id `PwrsRuntimeError` and the engine's own
text inside it (Windows PowerShell says "Windows PowerShell is in
NonInteractive mode"). A command that must run unattended
should take a parameter that gives the value instead of prompting.
The console host reads the replies to `read_line` and
`prompt_for_choice` from redirected standard input, but not to
`read_line_as_secure_string`, which reads the console device: a script
piping input to a command that prompts for a secret waits forever.

```text
this Series is in use by a call already running on this thread; it can be reached again once that call returns
```

A proxy object was used from inside an exclusive call into the same
object on the same thread: a method taking `&mut self`, or a script
block run while a cmdlet has the object borrowed through
`PsProxy::with_mut`. The usual case is a `&mut self` method given its
own object as a by-value argument, since the argument is read back
through the object's getters while the method has the only reference.
The object is fine; the call was refused instead of getting a second
reference to the value. A
`&self` method, a property read and a `with` borrow are shared entries
that nest, so they are never refused this way by each other.
Copy what the script needs out of `with`, and run the script after the
closure returns. A property read in the same place gives `$null`
instead of this message, since PowerShell's property adapter turns a
getter's exception into `$null`; see
[How To Pass Native Data Between Cmdlets](How-To-Pass-Native-Data.md).

```text
a proxy object of this module was expected, and a System.String was passed
a Hello.Counter was passed where another class, or another module's class, was expected
```

`PsProxy::with` or `with_mut` was called with an object that is not
the module's own object of that class. A `PsProxy<T>` parameter cannot
bind anything else, since the binder checks the type first, so this
comes from a `PsProxy` made from an arbitrary `PsObject` with
`FromPs`, or on Windows PowerShell from another module's object, since
every module there uses one runtime.

```text
namesake_probe::grammar::Segment is declared as Probe.Segment, which export_module! lists for namesake_probe::recurrence::Segment; PowerShell allows one type per name, compared without regard to case, so give one of them another name
```

A write of a `#[psclass]` value whose type `export_module!` does not
list, under a name a listed type has; its id is `PwrsClassNameTaken`.
`cargo pwrs build` refuses such a module, so this reaches a session only
from a library built another way. A type's class is found by its Rust
type, so the unlisted one has none and the write is refused. List it
under a name of its own. A type whose name nothing lists fails the same
write with `PwrsUnknownClass`.

```text
InvalidOperationException: sysctl 1 failed with 3 error.
```

This is a known issue of .NET on FreeBSD, not of PWRS. To read every
process, .NET lists them and then reads each one, and it throws this when
one ends between the two, instead of leaving it out. So `Get-Process` with
a name, `[System.Diagnostics.Process]::GetProcesses()` and anything else
that reads every process can fail now and then while other processes start
and end. In pwsh 7.5.5 on .NET 9.0.14, 6 of 300 lookups by a name failed
this way while other processes came and went, and none of 300 by an id.
FreeBSD's [bug 289022](https://bugs.freebsd.org/bugzilla/show_bug.cgi?id=289022)
reports the same error from the .NET port's build.
[dotnet/runtime #131534](https://github.com/dotnet/runtime/pull/131534) moves
the read into a `try` block, but one with no `catch`, so the exception still
reaches the caller. Look a process up by its id, which reads only that one,
or catch `InvalidOperationException` around the call and try again. PWRS
itself reads no process list.

## The shell exits with a memory allocation message

```text
memory allocation of <n> bytes failed
```

pwsh or powershell.exe printed this and ended. A module requested
memory through an allocation that cannot report failure
(`Vec::with_capacity`, `vec![0; n]`, a push that grows), the allocator
refused, and Rust then aborted the process.
An abort is not a panic: nothing at the boundary can catch it.

The fix is in the module. Memory whose size comes from input is
reserved first with `try_reserve` or `try_reserve_exact`, and `?`
turns a refusal into an ordinary error record with id
`PwrsOutOfMemory` and category `ResourceUnavailable`, after which the
next command runs. PWRS's own conversions of managed strings, arrays,
hashtables, `BigInteger` and `SecureString` values, and every string
parameter, reserve that way.

Two things stay fatal. An infallible allocation anywhere else, in the
module or in a crate it uses, still aborts; a custom global allocator
that returns null does not help, because Rust responds to the null
with the same abort. And on Linux, where the kernel overcommits memory by
default, a process can be ended by the out-of-memory killer before
any allocation reports failure.

## Tests fail before they run

```text
PWRS_MODULE is not set
```

The suite is being run directly rather than through
`cargo pwrs test`, which sets that variable to the built module
folder. The example suites check for it first and throw this; a suite
that imports with `Join-Path $env:PWRS_MODULE ...` and no check, as the
one `cargo pwrs new` writes does, stops with PowerShell's own
`Cannot bind argument to parameter 'Path' because it is null.` instead.
Run the command, or set the variable yourself and run `Invoke-Pester`.

```text
pwrs: Pester would not load in Core 7.6.7 from C:\Pester\Pester.psd1. It said: The specified module 'C:\Pester\Pester.psd1' was not loaded because no valid module file was found in any module directory. Set PWRS_PESTER_PATH to a Pester module that loads in this host to run the suites under that one.
```

`cargo pwrs test` could not import the Pester it names, in the host
it names. With `PWRS_PESTER_PATH` set, the path is that variable's,
here naming no module; without it, the path is the Pester 6.2.0 the
toolchain fetched. "It said" is the import's own error. Point
`PWRS_PESTER_PATH` at a Pester module that loads, or clear it to use
the fetched one.

The first `cargo pwrs test` on a machine fetches that Pester from
nuget.org, as the first build fetches the compiler. Where nuget.org
cannot be reached, save it with `Save-PSResource -Name Pester -Version
6.2.0 -Path <folder>` on a machine that can, copy the folder over, and
set `PWRS_PESTER_PATH` to `<folder>/Pester/6.2.0/Pester.psd1`.

## Nothing above matches

`PWRS_TRACE=1` prints both sides' counters to stderr, the Rust side's
every 10000 cmdlet instances and the managed side's every 10000 phases,
and `PWRS_TRACE=2` adds a Rust line at each instance, phase call and
phase found empty; see
[How To Trace A Module](How-To-Trace-A-Module.md). It has to be in
the environment the process inherits, because the Rust side reads it
with `getenv`: setting `$env:PWRS_TRACE` inside PowerShell was
observed on Linux to reach the managed counters only.

The status codes in every `failed with status N` message are listed
in [ABI Reference](ABI-Reference.md): 1 is a managed
exception, 2 a native panic, 3 a pipeline-thread-only entry called
from another thread, 4 an ABI mismatch, 5 a stopped pipeline.
