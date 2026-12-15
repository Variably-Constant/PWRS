//! The PowerShell a module runs in, for a module that uses an API only
//! some PowerShell releases have: [`engine`] reports PowerShell's version
//! and edition and the version of the .NET under it.

use crate::host::vtable;
use crate::pipeline::check;
use crate::PsResult;
use pwrs_sys::{PsEngineInfo, PsHandle, PS_EDITION_DESKTOP};
use std::sync::OnceLock;

/// A version as PowerShell and .NET write one, ordered as numbers
/// compare, so 7.10.0 comes after 7.9.0. It prints as `7.7.0`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl Version {
    pub const fn new(major: u32, minor: u32, patch: u32) -> Version {
        Version { major, minor, patch }
    }
}

impl core::fmt::Display for Version {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// Which PowerShell a module runs in, as `$PSVersionTable.PSEdition`
/// names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Edition {
    /// PowerShell 7 and later, on .NET.
    Core,
    /// Windows PowerShell 5.1, on .NET Framework.
    Desktop,
}

/// The PowerShell a module runs in, from [`engine`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Engine {
    /// PowerShell's version as `$PSVersionTable.PSVersion` shows it,
    /// without a prerelease label: 7.7.0, or 5.1.26100 in Windows
    /// PowerShell, whose third part is its build.
    pub version: Version,
    pub edition: Edition,
    /// The version of the .NET PowerShell runs on: .NET's, such as 11.0.0
    /// under PowerShell 7.7, or .NET Framework's, such as 4.8.9363 under
    /// Windows PowerShell.
    pub dotnet: Version,
}

impl Engine {
    /// Whether PowerShell's version is at least `major.minor`, such as
    /// `at_least(7, 7)` before an API PowerShell 7.7 added. Windows
    /// PowerShell, 5.1, is below every PowerShell 7.
    pub fn at_least(&self, major: u32, minor: u32) -> bool {
        (self.version.major, self.version.minor) >= (major, minor)
    }
}

/// The PowerShell this module runs in, read from the runtime the first
/// time it is asked for and kept for the process. Any thread, in
/// `on_load` and `on_import` too.
///
/// # Panics
///
/// Before the runtime has initialized the module, as every call into the
/// runtime does, and when the runtime cannot report it.
pub fn engine() -> &'static Engine {
    static ENGINE: OnceLock<Engine> = OnceLock::new();
    ENGINE.get_or_init(|| match read() {
        Ok(engine) => engine,
        Err(e) => panic!("pwrs: the runtime did not report the PowerShell this module runs in: {e}"),
    })
}

fn read() -> PsResult<Engine> {
    let mut info = PsEngineInfo::default();
    let mut err = PsHandle::NULL;
    let status = unsafe { (vtable().engine_info)(&mut info, &mut err) };
    check(status, err)?;
    Ok(Engine {
        version: Version::new(info.ps_major, info.ps_minor, info.ps_patch),
        edition: if info.edition == PS_EDITION_DESKTOP { Edition::Desktop } else { Edition::Core },
        dotnet: Version::new(info.dotnet_major, info.dotnet_minor, info.dotnet_patch),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_order_as_numbers_and_print_as_powershell_writes_them() {
        assert!(Version::new(7, 10, 0) > Version::new(7, 9, 5));
        assert!(Version::new(7, 7, 0) > Version::new(5, 1, 26100));
        assert_eq!(Version::new(7, 7, 0).to_string(), "7.7.0");
    }

    #[test]
    fn the_engine_is_what_the_runtime_reports() {
        let _host = crate::testing::install();
        assert_eq!(*engine(), crate::testing::FAKE_ENGINE);
    }

    #[test]
    fn at_least_compares_the_major_and_minor_version_alone() {
        let at = |major, minor, patch| Engine { version: Version::new(major, minor, patch), edition: Edition::Core, dotnet: Version::new(11, 0, 0) };
        assert!(at(7, 7, 0).at_least(7, 7));
        assert!(at(7, 7, 3).at_least(7, 6));
        assert!(!at(7, 6, 10).at_least(7, 7));
        assert!(at(8, 0, 0).at_least(7, 7));
        assert!(!at(5, 1, 26100).at_least(7, 4));
    }
}
