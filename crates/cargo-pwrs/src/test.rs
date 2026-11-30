//! `cargo pwrs test`: cargo test, then the module's Pester suite in
//! pwsh and, on Windows, in Windows PowerShell.

use std::process::Command;

use crate::build::{build, BuildOptions};
use crate::Error;
use pwrs_build::pwsh;

const PESTER_PS1: &str = include_str!("../scripts/pester.ps1");

/// The `PWRS_CPU_MAX` values a tier run may name on this machine, which
/// runs the suites: the ones the runtime's import check and `pwrs::cpu`
/// read, psABI levels on x86-64 and feature tiers on AArch64.
const CPU_TIERS: &[&str] = if cfg!(target_arch = "aarch64") {
    &["neon", "dotprod", "i8mm", "sve", "sve2", "native"]
} else {
    &["x86-64", "x86-64-v2", "x86-64-v3", "x86-64-v4", "native"]
};

/// The .NET switches, each set to 0, that limit pwsh's JIT to an x86-64
/// tier, so the hardware vectors a module's C# chooses between stay within
/// it. .NET 10 reads `EnableSSE42`, `EnableAVX2` and `EnableAVX512`, each
/// switching off a psABI level's extensions together; .NET 8 and 9 read
/// one switch an extension, `EnableSSE3` and `EnableAVX` taking the ones
/// that build on them along, and LZCNT standing apart. Each runtime ignores
/// the other's names, so a tier sets both.
fn jit_switches(tier: &str) -> &'static [&'static str] {
    match tier {
        "x86-64" => &["DOTNET_EnableSSE3", "DOTNET_EnableSSE42", "DOTNET_EnablePOPCNT", "DOTNET_EnableLZCNT", "DOTNET_EnableAVX", "DOTNET_EnableAVX2", "DOTNET_EnableBMI1", "DOTNET_EnableBMI2", "DOTNET_EnableAVX512F", "DOTNET_EnableAVX512"],
        "x86-64-v2" => &["DOTNET_EnableLZCNT", "DOTNET_EnableAVX", "DOTNET_EnableAVX2", "DOTNET_EnableBMI1", "DOTNET_EnableBMI2", "DOTNET_EnableAVX512F", "DOTNET_EnableAVX512"],
        "x86-64-v3" => &["DOTNET_EnableAVX512F", "DOTNET_EnableAVX512"],
        _ => &[],
    }
}

/// The extensions above an x86-64 tier, as `System.Runtime.Intrinsics.X86`
/// names them, of which pwsh's JIT must report none under that tier.
fn above_tier(tier: &str) -> &'static [&'static str] {
    match tier {
        "x86-64" => &["Sse3", "Ssse3", "Sse41", "Sse42", "Popcnt", "Avx", "Avx2", "Fma", "Bmi1", "Bmi2", "Lzcnt", "Avx512F", "Avx512BW", "Avx512CD", "Avx512DQ"],
        "x86-64-v2" => &["Avx", "Avx2", "Fma", "Bmi1", "Bmi2", "Lzcnt", "Avx512F", "Avx512BW", "Avx512CD", "Avx512DQ"],
        "x86-64-v3" => &["Avx512F", "Avx512BW", "Avx512CD", "Avx512DQ"],
        _ => &[],
    }
}

/// The lowest x86-64 tier a .NET's JIT runs at, which no switch lowers.
/// The x64 JIT of .NET 11 and later starts only on x86-64-v2 and keeps
/// its extensions under any switch; earlier versions run at x86-64.
fn jit_floor(dotnet_major: u32) -> Option<&'static str> {
    (dotnet_major >= 11).then_some("x86-64-v2")
}

/// The extensions above `tier` that a JIT whose lowest tier is `floor`
/// keeps under the tier's switches: those the floor has. None when the
/// floor is at or below the tier.
fn kept_by_floor(tier: &str, floor: Option<&str>) -> Vec<&'static str> {
    let Some(floor) = floor else { return Vec::new() };
    let above_floor = above_tier(floor);
    above_tier(tier).iter().copied().filter(|e| !above_floor.contains(e)).collect()
}

/// Whether Windows PowerShell runs `Vector<T>` unaccelerated under `tier`.
/// Its .NET Framework 4.8 JIT reads no switch an extension and widens
/// `Vector<T>` to AVX2 wherever the CPU has it, so below x86-64-v3 the one
/// switch it reads, `COMPlus_FeatureSIMD=0`, turns its vectors off.
fn netfx_vectors_off(tier: &str) -> bool {
    matches!(tier, "x86-64" | "x86-64-v2")
}

/// What pwsh's JIT reports with a tier's switches set: its .NET's major
/// version, and the extensions above the tier it still has.
struct JitReport {
    dotnet_major: u32,
    still: Vec<String>,
}

/// pwsh's JIT with `tier`'s switches set, read from a pwsh started for
/// the purpose; none for a tier no switch limits.
fn jit_reports_above(tier: &str) -> Result<Option<JitReport>, Error> {
    let above = above_tier(tier);
    if above.is_empty() {
        return Ok(None);
    }
    let names = above.iter().map(|n| format!("'{n}'")).collect::<Vec<_>>().join(",");
    let probe = format!("[Environment]::Version.Major; @({names}) | Where-Object {{ ([type]('System.Runtime.Intrinsics.X86.' + $_))::IsSupported }}");
    let cache = pwsh::OwnCache::new()?;
    let mut cmd = Command::new(pwsh::pwsh_exe());
    cache.give(&mut cmd);
    for switch in jit_switches(tier) {
        cmd.env(switch, "0");
    }
    let out = pwrs_build::trace::output(cmd.args(["-NoProfile", "-NonInteractive", "-Command", &probe]))
        .map_err(|e| Error::msg(format!("cannot run pwsh to check its JIT: {e}")))?;
    if !out.status.success() {
        return Err(Error::msg(format!("pwsh could not report its JIT's extensions under PWRS_CPU_MAX={tier}: {}", String::from_utf8_lossy(&out.stderr).trim())));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut words = text.split_whitespace();
    let first = words
        .next()
        .ok_or_else(|| Error::msg(format!("pwsh printed no .NET version under PWRS_CPU_MAX={tier}")))?;
    let dotnet_major: u32 = first
        .parse()
        .map_err(|e| Error::msg(format!("pwsh's .NET version under PWRS_CPU_MAX={tier} read '{first}', not a number: {e}")))?;
    Ok(Some(JitReport { dotnet_major, still: words.map(str::to_string).collect() }))
}

/// Refuses the tier run when pwsh's JIT reports an extension above `tier`
/// under its switches that its .NET's lowest tier does not keep: a .NET
/// reading none of them would test the machine's own level under the
/// tier's name. Returns the line to print when that lowest tier keeps
/// some, since the run then holds the module's Rust and `Pwrs.Cpu` at
/// `tier` and .NET's own vectors at its floor.
fn check_jit_tier(tier: &str) -> Result<Option<String>, Error> {
    let Some(report) = jit_reports_above(tier)? else { return Ok(None) };
    let floor = jit_floor(report.dotnet_major);
    let kept = kept_by_floor(tier, floor);
    let beyond: Vec<&str> = report.still.iter().map(String::as_str).filter(|e| !kept.contains(e)).collect();
    if !beyond.is_empty() {
        return Err(Error::msg(format!(
            "pwsh's .NET JIT still reports {} under PWRS_CPU_MAX={tier}: this .NET reads none of {}, so the module's C# vector paths would run above the tier",
            beyond.join(", "),
            jit_switches(tier).join(", ")
        )));
    }
    match floor {
        Some(floor) if !report.still.is_empty() => Ok(Some(format!(
            "pwrs: pwsh's .NET {} JIT runs no lower than {floor}, so under PWRS_CPU_MAX={tier} it keeps {}; the module's Rust and Pwrs.Cpu run at {tier}",
            report.dotnet_major,
            report.still.join(", ")
        ))),
        _ => Ok(None),
    }
}

/// `cargo test`, the build, and the Pester suites; then the suites once
/// more under each of `cpu_tiers` (the manifest's `test-cpu-tiers` when
/// `None`), with `PWRS_CPU_MAX` set to it in the hosts' environment and,
/// on x86-64, each host's JIT limited to it, so every kernel tier a module
/// dispatches between, in Rust or in its C#, runs on one machine.
pub fn run(opts: &BuildOptions, cpu_tiers: Option<&[String]>) -> Result<(), Error> {
    if let Some(tiers) = cpu_tiers {
        check_tiers(tiers)?;
    }
    // The Pester is found before anything builds, so a fetch that fails
    // stops the command at once.
    let tests = opts.manifest_dir.join("tests");
    let pester = if tests.is_dir() { Some(pester_path()?) } else { None };
    let status = pwrs_build::trace::status(Command::new("cargo").arg("test").args(opts.feature_args()).current_dir(&opts.manifest_dir))
        .map_err(|e| Error::msg(format!("cannot run cargo test: {e}")))?;
    if !status.success() {
        return Err(Error::msg(format!("cargo test failed with {status}")));
    }

    let built = build(opts)?;
    let Some(pester_path) = pester else {
        eprintln!("pwrs: no tests/ directory, skipping Pester");
        return Ok(());
    };
    let pwrs_dir = match built.module_dir.parent() {
        Some(p) => p.to_path_buf(),
        None => return Err(Error::msg("module dir has no parent")),
    };
    let script = pwsh::materialize_script(&pwrs_dir.join("work"), "pester.ps1", PESTER_PS1)?;
    let args = [built.module_dir.display().to_string(), tests.display().to_string(), pester_path];

    // Each host writes what it exercised to its own file in here,
    // named for its process. The variable reaches them because a
    // child inherits this process's environment, and the hosts are
    // spawned one after another from this thread.
    let surface_dir = pwrs_dir.join("work").join("surface");
    let _cleared = std::fs::remove_dir_all(&surface_dir);
    // SAFETY: no other thread is running: the one a streamed host run reads the host's errors on ends before that run returns.
    unsafe { std::env::set_var("PWRS_SURFACE_DIR", &surface_dir) };
    // A PsObject method called from a worker the module started is
    // refused under test, where a release build would let it through.
    // SAFETY: no other thread is running: the one a streamed host run reads the host's errors on ends before that run returns.
    unsafe { std::env::set_var("PWRS_THREAD_CHECK", "1") };

    // Each host's output reaches the console as Pester writes it, so a
    // test that never returns is on screen by name.
    eprintln!("pwrs: Pester in pwsh");
    pwsh::stream_pwsh_script(&script, &args)?;

    if cfg!(windows) {
        eprintln!("pwrs: Pester in Windows PowerShell");
        pwsh::stream_winps_script(&script, &args)?;
    }

    let tiers: &[String] = match cpu_tiers {
        Some(t) => t,
        None => {
            check_tiers(&built.test_cpu_tiers)?;
            &built.test_cpu_tiers
        }
    };
    for tier in tiers {
        let switches = jit_switches(tier);
        // SAFETY: no other thread is running: the one a streamed host run reads the host's errors on ends before that run returns.
        unsafe { std::env::set_var("PWRS_CPU_MAX", tier) };
        for switch in switches {
            // SAFETY: as above.
            unsafe { std::env::set_var(switch, "0") };
        }
        let pwsh_run = check_jit_tier(tier).and_then(|floor_line| {
            if let Some(line) = floor_line {
                eprintln!("{line}");
            }
            eprintln!("pwrs: Pester in pwsh under PWRS_CPU_MAX={tier}");
            pwsh::stream_pwsh_script(&script, &args)
        });
        let winps_run = if cfg!(windows) && pwsh_run.is_ok() {
            let vectors_off = netfx_vectors_off(tier);
            if vectors_off {
                // SAFETY: as above.
                unsafe { std::env::set_var("COMPlus_FeatureSIMD", "0") };
                eprintln!("pwrs: Pester in Windows PowerShell under PWRS_CPU_MAX={tier}, Vector<T> unaccelerated");
            } else {
                eprintln!("pwrs: Pester in Windows PowerShell under PWRS_CPU_MAX={tier}");
            }
            let run = pwsh::stream_winps_script(&script, &args);
            if vectors_off {
                // SAFETY: as above.
                unsafe { std::env::remove_var("COMPlus_FeatureSIMD") };
            }
            run
        } else {
            Ok(())
        };
        // SAFETY: no other thread is running: the one a streamed host run reads the host's errors on ends before that run returns.
        unsafe { std::env::remove_var("PWRS_CPU_MAX") };
        for switch in switches {
            // SAFETY: as above.
            unsafe { std::env::remove_var(switch) };
        }
        pwsh_run?;
        winps_run?;
    }

    report_surface(&built.module, &surface_dir)
}

/// The Pester module the suites import in each host: the one
/// `PWRS_PESTER_PATH` names, else the pinned one the toolchain fetches.
fn pester_path() -> Result<String, Error> {
    match std::env::var("PWRS_PESTER_PATH") {
        Ok(path) if !path.is_empty() => Ok(path),
        Err(std::env::VarError::NotUnicode(raw)) => Ok(raw.to_string_lossy().into_owned()),
        Ok(_) | Err(std::env::VarError::NotPresent) => Ok(pwrs_build::toolchain::Toolchain::ensure()?.pester()?.display().to_string()),
    }
}

/// Refuses a tier the runtime would refuse, before anything runs.
fn check_tiers(tiers: &[String]) -> Result<(), Error> {
    for t in tiers {
        if !CPU_TIERS.contains(&t.as_str()) {
            return Err(Error::msg(format!("cpu tier '{t}' is not one of {}", CPU_TIERS.join(", "))));
        }
    }
    Ok(())
}

/// Prints the module's declarations the suite did not exercise. A
/// finding does not fail the run: it names a missing test or a
/// declaration the body does not follow, and only the author can tell
/// which.
fn report_surface(module: &crate::descriptor::Module, dir: &std::path::Path) -> Result<(), Error> {
    let mut unread = Vec::new();
    let seen = crate::surface::read(dir, &mut unread)?;
    for note in &unread {
        eprintln!("{note}");
    }
    let findings = crate::surface::findings(module, &seen);
    if findings.is_empty() {
        eprintln!("pwrs: surface check: every cmdlet ran, every pipeline parameter took a record, every ShouldProcess cmdlet called should_process");
        return Ok(());
    }
    eprintln!("{}", surface_summary(findings.len()));
    for f in &findings {
        eprintln!("  {f}");
    }
    Ok(())
}

/// The line the surface check prints before its `count` findings.
fn surface_summary(count: usize) -> String {
    let verb = if count == 1 { "was" } else { "were" };
    format!("pwrs: surface check: {count} of the module's declarations {verb} not exercised")
}

#[cfg(test)]
mod tests {
    use super::PESTER_PS1;
    use pwrs_build::pwsh;

    #[test]
    fn a_tier_the_runtime_would_refuse_is_refused_before_anything_runs() {
        let tiers = |names: &[&str]| -> Vec<String> { names.iter().map(|s| s.to_string()).collect() };
        // This machine's own tier names pass. An extension, which names no
        // tier, and the other architecture's tier are refused, as the
        // runtime refuses them.
        let (own, extension, other) = if cfg!(target_arch = "aarch64") {
            (["neon", "sve2", "native"], "crc", "x86-64-v3")
        } else {
            (["x86-64", "x86-64-v3", "native"], "avx2", "sve2")
        };
        assert!(super::check_tiers(&tiers(&own)).is_ok());
        for refused in [extension, other] {
            let e = super::check_tiers(&tiers(&[own[1], refused])).expect_err(refused);
            assert!(e.to_string().contains(&format!("'{refused}'")), "{e}");
        }
    }

    #[test]
    fn each_x86_tier_names_the_switches_of_both_dotnet_schemes() {
        let has = |tier: &str, switch: &str| super::jit_switches(tier).contains(&switch);
        // .NET 10's switch for the level above the tier, and .NET 8 and
        // 9's for each extension of it, LZCNT included.
        assert!(has("x86-64", "DOTNET_EnableSSE42") && has("x86-64", "DOTNET_EnableSSE3") && has("x86-64", "DOTNET_EnableLZCNT"));
        assert!(has("x86-64-v2", "DOTNET_EnableAVX2") && has("x86-64-v2", "DOTNET_EnableAVX") && has("x86-64-v2", "DOTNET_EnableLZCNT"));
        assert!(has("x86-64-v3", "DOTNET_EnableAVX512") && has("x86-64-v3", "DOTNET_EnableAVX512F"));
        for tier in ["x86-64-v4", "native", "neon", "sve2"] {
            assert!(super::jit_switches(tier).is_empty() && super::above_tier(tier).is_empty(), "{tier}");
        }
        // A lower tier withholds everything a higher one does.
        for (lower, upper) in [("x86-64", "x86-64-v2"), ("x86-64-v2", "x86-64-v3")] {
            assert!(super::above_tier(upper).iter().all(|e| super::above_tier(lower).contains(e)), "{lower} under {upper}");
            assert!(super::jit_switches(upper).iter().all(|s| super::jit_switches(lower).contains(s)), "{lower} under {upper}");
        }
        assert!(super::netfx_vectors_off("x86-64") && super::netfx_vectors_off("x86-64-v2") && !super::netfx_vectors_off("x86-64-v3"));
    }

    #[test]
    fn a_dotnet_floor_keeps_only_the_extensions_it_has() {
        assert_eq!(super::jit_floor(10), None);
        assert_eq!(super::jit_floor(11), Some("x86-64-v2"));
        let v2 = Some("x86-64-v2");
        assert_eq!(super::kept_by_floor("x86-64", v2), ["Sse3", "Ssse3", "Sse41", "Sse42", "Popcnt"]);
        for tier in ["x86-64-v2", "x86-64-v3", "x86-64-v4", "native"] {
            assert!(super::kept_by_floor(tier, v2).is_empty(), "{tier}");
        }
        assert!(super::kept_by_floor("x86-64", None).is_empty());
    }

    /// The pwsh on this machine limits its JIT under each tier's switches
    /// down to its .NET's lowest tier and keeps exactly that tier's
    /// extensions, so a .NET that renames a switch or raises its lowest
    /// tier fails here, before a tier run would test the machine's own
    /// level under the tier's name.
    #[test]
    fn the_pwsh_here_holds_its_jit_under_each_tiers_switches() {
        if !cfg!(target_arch = "x86_64") {
            eprintln!("skipped: the switches are x86-64's");
            return;
        }
        if let Err(e) = pwsh::pshome() {
            eprintln!("skipped: no pwsh to run ({e})");
            return;
        }
        for tier in ["x86-64", "x86-64-v2", "x86-64-v3"] {
            let report = super::jit_reports_above(tier).expect("pwsh reports its JIT's extensions").expect("a tier with switches is probed");
            let mut still = report.still.clone();
            still.sort();
            let mut kept: Vec<String> = super::kept_by_floor(tier, super::jit_floor(report.dotnet_major)).iter().map(|e| e.to_string()).collect();
            kept.sort();
            assert_eq!(still, kept, "pwsh's .NET {} JIT under {tier}'s switches", report.dotnet_major);
        }
    }

    #[test]
    fn the_surface_summary_agrees_with_its_count() {
        assert_eq!(super::surface_summary(1), "pwrs: surface check: 1 of the module's declarations was not exercised");
        assert_eq!(super::surface_summary(2), "pwrs: surface check: 2 of the module's declarations were not exercised");
    }

    /// A Pester that will not load is reported as that, on one line of
    /// stderr naming what was tried, what it said and the variable that
    /// overrides it, rather than as the bare Import-Module error.
    #[test]
    fn a_pester_that_will_not_load_names_itself_and_the_override() {
        if let Err(e) = pwsh::pshome() {
            eprintln!("skipped: no pwsh to run pester.ps1 in ({e})");
            return;
        }
        let dir = std::env::temp_dir().join(format!("pwrs-pester-probe-{}", std::process::id()));
        let pester = dir.join("Pester");
        std::fs::create_dir_all(&pester).expect("create the fake Pester");
        let psm1 = pester.join("Pester.psm1");
        std::fs::write(&psm1, "throw 'this Pester is broken on purpose'\n").expect("write the fake Pester");
        let script = pwsh::materialize_script(&dir, "pester.ps1", PESTER_PS1).expect("write pester.ps1");
        let args = [dir.display().to_string(), dir.display().to_string(), psm1.display().to_string()];
        let err = match pwsh::run_pwsh_tool(&script, &args) {
            Ok(out) => panic!("a Pester that throws on import was reported as a run: {out}"),
            Err(e) => e.to_string(),
        };
        let line = match err.lines().find(|l| l.contains("Pester would not load")) {
            Some(l) => l,
            None => panic!("no report line in: {err}"),
        };
        assert!(line.contains(&psm1.display().to_string()), "{line}");
        assert!(line.contains("It said: this Pester is broken on purpose."), "{line}");
        assert!(line.contains("PWRS_PESTER_PATH"), "{line}");
    }
}
