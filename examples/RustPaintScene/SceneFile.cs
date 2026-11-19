using System.ComponentModel;
using System.Runtime.InteropServices;

namespace RustPaintScene;

/// <summary>Writes only to a new file in a private, empty directory supplied by the user.</summary>
public static class SceneFile
{
    private const UnixFileMode PRIVATE_MODE = UnixFileMode.UserRead | UnixFileMode.UserWrite | UnixFileMode.UserExecute;

    /// <summary>Checks an absolute destination and its existing empty private directory.</summary>
    public static void ValidateDestination(string path)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(path);
        if (!Path.IsPathFullyQualified(path) || path.EndsWith(Path.DirectorySeparatorChar))
        {
            throw new ArgumentException("Supply an absolute path for a new output file.", nameof(path));
        }
        string fullPath = Path.GetFullPath(path);
        if (!string.Equals(path, fullPath, StringComparison.Ordinal))
        {
            throw new ArgumentException("Output path must be normalized (no '.' or '..' segments).", nameof(path));
        }
        string? parent = Path.GetDirectoryName(fullPath);
        if (parent is null || string.IsNullOrEmpty(Path.GetFileName(fullPath)))
        {
            throw new ArgumentException("Supply a file inside an existing dedicated directory.", nameof(path));
        }
        if (OperatingSystem.IsWindows() || (!OperatingSystem.IsMacOS() && !OperatingSystem.IsLinux()))
        {
            throw new PlatformNotSupportedException("The private-directory ownership check supports macOS and Linux only.");
        }
        DirectoryInfo directory = new(parent);
        if (!directory.Exists || directory.LinkTarget is not null)
        {
            throw new IOException("Output parent must be an existing directory, not a symlink.");
        }
        if (OwnerId(parent) != GetEffectiveUserId() || File.GetUnixFileMode(parent) != PRIVATE_MODE)
        {
            throw new IOException("Output parent must be owned by the effective user with mode 0700.");
        }
        if (Directory.EnumerateFileSystemEntries(parent).Any())
        {
            throw new IOException("Output parent must be empty and dedicated to this scene.");
        }
    }

    /// <summary>Creates a new file without overwriting. A failed write may leave a partial file.</summary>
    public static void WriteNew(string path, ReadOnlySpan<byte> json) => WriteNew(path, json, null);

    // Test seam simulates another process creating the final component after validation.
    internal static void WriteNew(string path, ReadOnlySpan<byte> json, Action? afterValidation)
    {
        if (json.IsEmpty || json.Length > 1024 * 1024)
        {
            throw new InvalidDataException("Invalid scene byte length.");
        }
        ValidateDestination(path);
        afterValidation?.Invoke();
        // CreateNew also refuses a file or symlink that appears after the empty-directory check.
        FileStream stream = new(path, FileMode.CreateNew, FileAccess.Write, FileShare.None);
        try
        {
            using (stream)
            {
                stream.Write(json);
                stream.Flush();
            }
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            throw new IOException($"Writing '{path}' failed; a partial file may remain. It was not removed.", error);
        }
    }

    // lstat avoids following a symlink in the final directory component. The offsets are the 64-bit
    // Darwin / Linux stat ABIs; fail closed for unrecognized platforms or architectures. Ancestor
    // replacement between validation and open is still possible: this is not a directory-fd sandbox.
    private static uint OwnerId(string path)
    {
        (int ownerOffset, int modeOffset, bool shortMode) =
            (OperatingSystem.IsMacOS(), OperatingSystem.IsLinux(), RuntimeInformation.ProcessArchitecture) switch
            {
                (true, _, Architecture.X64 or Architecture.Arm64) => (16, 4, true),
                (_, true, Architecture.X64) => (28, 24, false),
                (_, true, Architecture.Arm64) => (24, 16, false),
                _ => throw new PlatformNotSupportedException("Unsupported 64-bit Unix stat ABI.")
            };
        byte[] buffer = new byte[512];
        if (LStat(path, buffer) != 0)
        {
            throw new IOException($"Cannot inspect output directory: {new Win32Exception(Marshal.GetLastPInvokeError()).Message}");
        }
        uint mode = shortMode ? BitConverter.ToUInt16(buffer, modeOffset) : BitConverter.ToUInt32(buffer, modeOffset);
        if ((mode & 0xF000) != 0x4000)
        {
            throw new IOException("Output parent must be a directory, not a symlink.");
        }
        return BitConverter.ToUInt32(buffer, ownerOffset);
    }

    [DllImport("libc", EntryPoint = "lstat", SetLastError = true)]
    private static extern int LStat([MarshalAs(UnmanagedType.LPUTF8Str)] string path, [Out] byte[] stat);

    [DllImport("libc", EntryPoint = "geteuid")]
    private static extern uint GetEffectiveUserId();
}
