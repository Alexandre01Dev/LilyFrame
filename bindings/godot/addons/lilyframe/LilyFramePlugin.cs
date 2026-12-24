#nullable enable
using Godot;
using LilyFrame.Embed;

namespace LilyFrame;

/// <summary>The native library, opened once from this addon.</summary>
internal static class LilyFramePlugin
{
    private static bool _open;

    /// <summary>
    /// An application that keeps the library elsewhere calls <see cref="Library.Open"/> before its first page, or sets
    /// $LILYFRAME_EMBED. An exported game has it beside its assemblies (LilyFrame.props), where
    /// <see cref="Library"/> looks.
    /// </summary>
    public static void Open()
    {
        if (_open)
        {
            return;
        }
        string file = OS.HasFeature("windows") ? "windows/lilyframe_embed.dll"
            : OS.HasFeature("macos") ? "macos/liblilyframe_embed.dylib"
            : "linuxbsd/liblilyframe_embed.so";
        bool here = OS.HasFeature("editor") && !OS.HasEnvironment("LILYFRAME_EMBED");
        try
        {
            Library.Open(here ? ProjectSettings.GlobalizePath("res://addons/lilyframe/bin/" + file) : null,
                dataFolder: ProjectSettings.GlobalizePath("user://lilyframe"), frog: Frog());
        }
        catch (EmbedException e) when (e.Status == Status.AlreadySet)
        {
            // The application opened it.
        }
        _open = true;
    }

    /// <summary>Froglet's compiler: $LILYFRAME_FROG, else the project's setting lilyframe/frog, else the PATH's. An
    /// exported game holds pages that are built, and has none.</summary>
    private static string? Frog()
    {
        if (!OS.HasFeature("editor"))
        {
            return "";
        }
        string chosen = ProjectSettings.GetSetting("lilyframe/frog", "").AsString();
        return OS.HasEnvironment("LILYFRAME_FROG") || chosen == "" ? null : ProjectSettings.GlobalizePath(chosen);
    }
}
