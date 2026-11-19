namespace RustPaintScene;

/// <summary>Command-line entry point for the opt-in scene producer.</summary>
public static class SceneCommand
{
    /// <summary>Validates two positional arguments, then writes a new scene or reports an error.</summary>
    public static int Run(string[] args, TextWriter output, TextWriter errorOutput)
    {
        if (args.Length != 2 || args.Any(arg => string.IsNullOrWhiteSpace(arg) || arg.StartsWith('-')))
        {
            errorOutput.WriteLine("Usage: RustPaintScene <trusted absolute native library path> <new absolute output file>");
            return 2;
        }
        try
        {
            SceneFile.ValidateDestination(args[1]);
            byte[] json = SceneProducer.Create(args[0]);
            SceneFile.WriteNew(args[1], json);
            output.WriteLine($"Wrote {json.Length} bytes to {args[1]} (one Rust layout batch).");
            return 0;
        }
        catch (Exception error) when (error is ArgumentException or IOException or UnauthorizedAccessException
            or DllNotFoundException or BadImageFormatException or EntryPointNotFoundException or NotSupportedException
            or InvalidOperationException)
        {
            errorOutput.WriteLine(error.Message);
            return 1;
        }
    }
}
