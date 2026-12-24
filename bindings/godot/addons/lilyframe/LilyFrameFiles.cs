#nullable enable
using System;
using System.IO;
using Godot;
using LilyFrame.Embed;

namespace LilyFrame;

/// <summary>Where a project keeps its pages and its scripts.</summary>
public static class LilyFrameFiles
{
    /// <summary>A Froglet script without a page (.flet), for rules, tools and mods, started. In a game run by the
    /// editor, it is loaded again when its file is saved. Dispose it.</summary>
    /// <param name="file">As for <see cref="PathOf"/>.</param>
    /// <exception cref="EmbedException">Why it is not there: for a mistake in it, the file, the line and the
    /// column.</exception>
    public static LilyFrame.Embed.Script OpenScript(string file)
    {
        LilyFramePlugin.Open();
        return LilyFrame.Embed.Script.Open(PathOf(file), new ViewOptions
        {
            Width = 1,
            Height = 1,
            Watch = OS.HasFeature("editor"),
            Report = text => GD.PushError($"LilyFrame: {text}"),
        });
    }

    /// <summary>The whole path of a page: from res://, from user://, or as it is. An exported game has no res:// on the
    /// disk: the page is looked for beside the game (macOS: in the application's Resources). An address of the web is
    /// itself.</summary>
    public static string PathOf(string file)
    {
        if (Page.IsAddress(file))
        {
            return file;
        }
        const string PROJECT = "res://";
        if (!file.StartsWith(PROJECT, StringComparison.Ordinal) || OS.HasFeature("editor"))
        {
            return ProjectSettings.GlobalizePath(file);
        }
        string game = Path.GetDirectoryName(OS.GetExecutablePath()) ?? "";
        string beside = OS.HasFeature("macos") ? "../Resources" : "";
        return Path.GetFullPath(Path.Combine(game, beside, file.Substring(PROJECT.Length)));
    }
}
