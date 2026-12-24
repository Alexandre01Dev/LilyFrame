using System.Runtime.CompilerServices;
using LilyFrame.Embed;

/// <summary>What is right and what is not, counted.</summary>
static class Checks
{
    private static int _checks;
    private static int _failures;

    public static int Result()
    {
        Console.WriteLine($"{_checks} checks, {_failures} failed");
        return _failures == 0 ? 0 : 1;
    }

    public static void Is(bool ok, string what, [CallerLineNumber] int line = 0, [CallerFilePath] string file = "")
    {
        _checks++;
        if (!ok)
        {
            _failures++;
            Console.WriteLine($"  {Path.GetFileName(file)}:{line}: not so: {what}");
        }
    }

    public static T? Throws<T>(Action call, [CallerLineNumber] int line = 0, [CallerFilePath] string file = "")
        where T : Exception
    {
        try
        {
            call();
        }
        catch (T e)
        {
            _checks++;
            return e;
        }
        Is(false, $"{typeof(T).Name} is thrown", line, file);
        return null;
    }

    /// <summary>The call fails with this status; what the library says of it.</summary>
    public static string? Fails(Status status, Action call, [CallerLineNumber] int line = 0,
        [CallerFilePath] string file = "")
    {
        EmbedException? thrown = Throws<EmbedException>(call, line, file);
        Is(thrown?.Status == status, $"{status}, not {thrown?.Status}: {thrown?.Message}", line, file);
        return thrown?.Message;
    }

    /// <summary>The colour at a point of the page, in CSS pixels: 0xrrggbb.</summary>
    public static int Colour(byte[] bgra, Frame picture, int x, int y)
    {
        int at = (int)(y * picture.Scale) * picture.Stride + (int)(x * picture.Scale) * 4;
        return bgra[at + 2] << 16 | bgra[at + 1] << 8 | bgra[at];
    }
}
