namespace NativePaintScene;

/// <summary>Opt-in managed layout fixture producer; writes demo JSON, never renders or starts a host.</summary>
public static class Program
{
    /// <summary>Writes the fixed paint scene to the explicitly supplied new output file.</summary>
    public static int Main(string[] args) => Run(args, Console.Out, Console.Error);

    /// <summary>Runs the demo; output must be a new .json file in an existing empty temporary directory.</summary>
    public static int Run(string[] args, TextWriter output, TextWriter error) => Run(args, output, error, null);

    // Per-invocation test hooks exercise target races and partial failures without new command-line options.
    internal sealed record WriteHooks(Action<string>? BeforeFileCreated = null,
        Action<Stream>? AfterFileCreated = null);

    internal static int Run(string[] args, TextWriter output, TextWriter error, WriteHooks? hooks)
    {
        if (args.Length != 1 || string.IsNullOrWhiteSpace(args[0]) ||
            args[0].StartsWith("-", StringComparison.Ordinal))
        {
            error.WriteLine("Usage: NativePaintScene <absolute-new-json-file-in-empty-temp-directory>");
            return 2;
        }

        bool outputMayRemain = false;
        try
        {
            string path = ValidateOutputPath(args[0]);
            byte[] json = PaintScene.CreateJson(); // Finish layout, validation and serialization before opening a file.
            // Recheck the directory as well, but this is not a sandbox against malicious concurrent parent renames.
            ValidateOutputPath(path);
            hooks?.BeforeFileCreated?.Invoke(path);
            outputMayRemain = true;
            using (FileStream file = new FileStream(path, FileMode.CreateNew, FileAccess.Write, FileShare.None))
            {
                hooks?.AfterFileCreated?.Invoke(file);
                file.Write(json);
            }
            output.WriteLine($"Wrote {path} (lilly-paint-rects v1, managed fixed fixture; no rendering).");
            return 0;
        }
        catch (Exception exception) when (exception is IOException or UnauthorizedAccessException or
                                           ArgumentException or NotSupportedException or
                                           System.Security.SecurityException or InvalidOperationException)
        {
            error.WriteLine($"Could not create native paint scene: {exception.Message}");
            if (outputMayRemain)
            {
                error.WriteLine("Partial output may remain; no files were removed. " +
                    "Use a new mktemp directory to retry.");
            }
            return 1;
        }
    }

    private static string ValidateOutputPath(string argument)
    {
        if (!Path.IsPathFullyQualified(argument) ||
            argument.Split(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar)
                .Any(part => part is "." or "..") ||
            !string.Equals(Path.GetExtension(argument), ".json", StringComparison.Ordinal))
        {
            throw new ArgumentException("Supply an absolute new .json file path without '.' or '..' segments.");
        }
        string path = Path.GetFullPath(argument);
        string directory = Path.GetDirectoryName(path) ?? throw new ArgumentException("Missing output directory.");
        string tempRoot = Path.TrimEndingDirectorySeparator(Path.GetFullPath(Path.GetTempPath()));
        string? parent = Path.GetDirectoryName(directory);
        // A direct child of the system temp root, not the root itself, limits accidental writes to host files.
        // The system temp root and its OS-managed ancestors are trusted (e.g. macOS /var -> /private/var).
        if (!string.Equals(parent, tempRoot, StringComparison.Ordinal) || !Directory.Exists(directory))
        {
            throw new ArgumentException("Use an existing empty directory directly under the system temp root " +
                "(create one with mktemp -d); no directories will be created.");
        }
        DirectoryInfo info = new DirectoryInfo(directory);
        if (info.LinkTarget is not null || (info.Attributes & FileAttributes.ReparsePoint) != 0)
        {
            throw new ArgumentException("The output directory must not be a symbolic link or reparse point.");
        }
        // Enumeration sees dangling symlinks too. Never follow, overwrite or delete any pre-existing entry.
        if (Directory.EnumerateFileSystemEntries(directory).Any())
        {
            throw new ArgumentException("The output directory must be empty; existing files or symlinks are refused.");
        }
        return path;
    }
}
