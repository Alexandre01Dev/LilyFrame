using System.Runtime.InteropServices;

namespace LilyFrame.UI.Interop;

/// <summary>
/// ABI 3: FrogEngine's text functions for every view of the process (<c>lfh_install_engine</c>): font fallback by
/// character, emoji sequences shaped as their face shapes them (a family, a skin tone, a keycap, a flag one glyph), a
/// cluster's advance. Without them a host's pages draw each code point of a sequence apart, as FrogLight would without
/// its engine.
/// </summary>
public sealed unsafe partial class RustHostView
{
    /// <summary><c>lfh_engine</c> (64 bytes on 64-bit): its size, the three functions, the reserved room NULL.</summary>
    [StructLayout(LayoutKind.Sequential)]
    internal struct EngineTable
    {
        public uint Size, Reserved0;
        public IntPtr FontFallbackRuns, FontShapeClusters, FontClusterAdvance;
        public IntPtr R0, R1, R2, R3;
    }

    /// <summary>
    /// Installs the engine's <c>font_fallback_runs</c>, <c>font_shape_clusters</c> and <c>font_cluster_advance</c> (their
    /// exports' addresses; zero for one the engine does not have) for the process, before the first view opens: the
    /// first call counts (<see cref="LfhStatus.AlreadySet"/> after). The library at
    /// <paramref name="trustedAbsoluteLibraryPath"/> is kept loaded for the process.
    /// </summary>
    public static LfhStatus InstallEngine(string trustedAbsoluteLibraryPath, IntPtr fontFallbackRuns, IntPtr fontShapeClusters, IntPtr fontClusterAdvance)
    {
        if (!Path.IsPathFullyQualified(trustedAbsoluteLibraryPath))
        {
            throw new ArgumentException("Supply a trusted absolute library path.", nameof(trustedAbsoluteLibraryPath));
        }
        IntPtr module = NativeLibrary.Load(trustedAbsoluteLibraryPath);
        var install = (delegate* unmanaged[Cdecl]<uint, EngineTable*, LfhStatus>)NativeLibrary.GetExport(module, "lfh_install_engine");
        EngineTable table = new()
        {
            Size = (uint)sizeof(EngineTable),
            FontFallbackRuns = fontFallbackRuns,
            FontShapeClusters = fontShapeClusters,
            FontClusterAdvance = fontClusterAdvance,
        };
        return install(ExpectedAbiVersion, &table);
    }
}
