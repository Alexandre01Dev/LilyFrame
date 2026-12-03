using System.Runtime.InteropServices;

namespace LilyFrame.UI.Interop;

/// <summary>
/// ABI 3 (added): the memory budget of the process's pages (<c>lfh_set_memory_budget</c>, <c>lfh_memory_govern</c>,
/// <c>lfh_memory_stats</c>; lilyframe-host's <c>memory</c>, on frog-memory). Made on the first caller's thread, which
/// alone governs it: the host calls <see cref="GovernMemory"/> between two frames, on its UI thread. Going past the
/// budget never stops a page: it is said and given to the black box. A library older than these exports answers
/// <see cref="LfhStatus.AbiMismatch"/>.
/// </summary>
public sealed unsafe partial class RustHostView
{
    /// <summary><c>lfh_memory_stats</c> (72 bytes): what the budget saw, in bytes and counts.</summary>
    [StructLayout(LayoutKind.Sequential)]
    public struct MemoryStats
    {
        public uint Size, Reserved;
        public ulong Budget, Usage, Peak, SoftLimit;
        public ulong SoftOvers, HardOvers, Released, PressureEvents;
    }

    /// <summary>The largest budget taken, in MB (<c>LFH_MAX_MEMORY_BUDGET_MB</c>).</summary>
    public const ulong MaxMemoryBudgetMb = 1UL << 20;

    /// <summary>Sets the budget in MB (0 turns it off); the first call makes it on this thread.</summary>
    public static LfhStatus SetMemoryBudget(string trustedAbsoluteLibraryPath, ulong budgetMb)
    {
        if (!TryExport(trustedAbsoluteLibraryPath, "lfh_set_memory_budget", out IntPtr f))
        {
            return LfhStatus.AbiMismatch;
        }
        return ((delegate* unmanaged[Cdecl]<ulong, LfhStatus>)f)(budgetMb);
    }

    /// <summary>The host's turn between two frames, on the budget's thread: the accounts pushed, a pass when asked.
    /// Nothing wakes the host for it: call it also while no frame is drawn (every 250 ms to 1 s), or the system's
    /// memory pressure waits for the next frame.</summary>
    public static LfhStatus GovernMemory(string trustedAbsoluteLibraryPath)
    {
        if (!TryExport(trustedAbsoluteLibraryPath, "lfh_memory_govern", out IntPtr f))
        {
            return LfhStatus.AbiMismatch;
        }
        return ((delegate* unmanaged[Cdecl]<LfhStatus>)f)();
    }

    /// <summary>What the budget saw (all 0 with none made), on the budget's thread.</summary>
    public static LfhStatus ReadMemoryStats(string trustedAbsoluteLibraryPath, out MemoryStats stats)
    {
        stats = new MemoryStats { Size = (uint)sizeof(MemoryStats) };
        if (!TryExport(trustedAbsoluteLibraryPath, "lfh_memory_stats", out IntPtr f))
        {
            return LfhStatus.AbiMismatch;
        }
        fixed (MemoryStats* p = &stats)
        {
            return ((delegate* unmanaged[Cdecl]<MemoryStats*, LfhStatus>)f)(p);
        }
    }

    /// <summary>The exports looked up, by library path and name (zero: missing): <see cref="GovernMemory"/> runs every
    /// frame, and loading the library again each time took the loader's lock and raised its count without end.</summary>
    private static readonly System.Collections.Concurrent.ConcurrentDictionary<(string Path, string Name), IntPtr> s_memoryExports = new();

    /// <summary>An export of the library at a trusted absolute path (loaded once, kept for the process), or false.</summary>
    private static bool TryExport(string trustedAbsoluteLibraryPath, string name, out IntPtr export)
    {
        if (!Path.IsPathFullyQualified(trustedAbsoluteLibraryPath))
        {
            throw new ArgumentException("Supply a trusted absolute library path.", nameof(trustedAbsoluteLibraryPath));
        }
        export = s_memoryExports.GetOrAdd((trustedAbsoluteLibraryPath, name), static key =>
        {
            IntPtr module = NativeLibrary.Load(key.Path);
            return NativeLibrary.TryGetExport(module, key.Name, out IntPtr found) ? found : IntPtr.Zero;
        });
        return export != IntPtr.Zero;
    }
}
