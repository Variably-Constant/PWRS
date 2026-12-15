using System;
using System.Management.Automation;
using System.Reflection;
using System.Runtime.InteropServices;

namespace Pwrs
{
    /// <summary>
    /// The PowerShell this runtime runs in and the .NET under it, read once
    /// per process. PowerShell's version is the engine's own
    /// <c>PSVersionInfo.PSVersion</c>, which <c>$PSVersionTable.PSVersion</c>
    /// shows and which Windows PowerShell keeps internal: 7.6.10, or
    /// 5.1.26100 there. The engine assembly's version is no substitute: it
    /// leaves out PowerShell 7's patch, reading 7.6.0.500 in 7.6.10, and is
    /// 3.0.0.0 in Windows PowerShell.
    /// </summary>
    internal static class Engine
    {
        /// <summary>PowerShell's version, its third part the patch, or Windows PowerShell's build.</summary>
        internal static readonly Version PowerShell = ReadPowerShell();

        /// <summary>Whether this is Windows PowerShell 5.1 on .NET Framework.</summary>
#if NET
        internal const bool Desktop = false;
#else
        internal const bool Desktop = true;
#endif

        /// <summary>
        /// The version of the .NET PowerShell runs on: <see cref="Environment.Version"/>
        /// on .NET, such as 11.0.0, and the version .NET Framework names in
        /// its description, such as 4.8.9363, where Environment.Version is
        /// the CLR's 4.0.30319.
        /// </summary>
        internal static readonly Version DotNet = ReadDotNet();

        /// <summary>Whether PowerShell's version is at least <paramref name="major"/>.<paramref name="minor"/>.</summary>
        internal static bool AtLeast(int major, int minor) =>
            PowerShell.Major > major || (PowerShell.Major == major && PowerShell.Minor >= minor);

        /// <summary>The engine's PSVersionInfo.PSVersion, or its assembly's major and minor version where no such property is found.</summary>
        private static Version ReadPowerShell()
        {
            Assembly engine = typeof(PSObject).Assembly;
            PropertyInfo? property = engine.GetType("System.Management.Automation.PSVersionInfo")?.GetProperty("PSVersion", BindingFlags.Static | BindingFlags.Public | BindingFlags.NonPublic);
            if (property?.GetValue(null) is Version version) return version;
            Version assembly = engine.GetName().Version ?? new Version(0, 0);
            return new Version(assembly.Major, assembly.Minor, 0);
        }

        private static Version ReadDotNet()
        {
#if NET
            return Environment.Version;
#else
            string description = RuntimeInformation.FrameworkDescription;
            string last = description.Substring(description.LastIndexOf(' ') + 1);
            return Version.TryParse(last, out Version? named) && named != null ? named : Environment.Version;
#endif
        }

        /// <summary>The three parts of <paramref name="v"/>, a missing third part as 0.</summary>
        internal static (uint Major, uint Minor, uint Patch) Parts(Version v) =>
            ((uint)Math.Max(0, v.Major), (uint)Math.Max(0, v.Minor), (uint)Math.Max(0, v.Build));
    }
}
