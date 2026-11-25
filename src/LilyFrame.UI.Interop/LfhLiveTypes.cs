using System.Runtime.InteropServices;

namespace LilyFrame.UI.Interop;

/// <summary>Bits of <see cref="LfhViewInfo.Flags"/> (<c>LFH_VIEW_*</c>, host ABI 3).</summary>
[Flags]
public enum LfhViewFlags : uint
{
    /// <summary>A bundle's page.</summary>
    None = 0,
    /// <summary>A site's page compiled in the process.</summary>
    Site = 1,
    /// <summary>A world of the JS bridge runs its scripts.</summary>
    Scripts = 2,
    /// <summary>They started (after the view's first frame).</summary>
    Started = 4,
    /// <summary>Shown as an installed app.</summary>
    App = 8,
    /// <summary>The bridge refused the capabilities: the world has none.</summary>
    CapabilitiesRefused = 16,
}

/// <summary>What a page's world was granted (<c>LFH_GRANT_*</c>, host ABI 3).</summary>
[Flags]
public enum LfhGrants : uint
{
    /// <summary>Nothing.</summary>
    None = 0,
    /// <summary>Files in the folders granted.</summary>
    Fs = 1,
    /// <summary>Programs on pseudo-terminals.</summary>
    Pty = 2,
    /// <summary>A script reads the clipboard during the user's gesture.</summary>
    ClipboardRead = 4,
    /// <summary>A script writes it during the user's gesture.</summary>
    ClipboardWrite = 8,
    /// <summary>The content's precompiled bytecode is run.</summary>
    TrustedBytecode = 16,
    /// <summary>Web and mail addresses opened without the user's gesture.</summary>
    OpenExternal = 32,
}

/// <summary>What a view is (<c>lfh_view_info</c>, 24 bytes, host ABI 3).</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly record struct LfhViewInfo(
    LfhViewFlags Flags, LfhGrants Granted, uint NodeCount, uint Frames, float ViewportWidth, float ViewportHeight);

/// <summary>Bits of <see cref="LfhSiteOptions.Flags"/> (<c>LFH_SITE_*</c>).</summary>
[Flags]
public enum LfhSiteFlags : uint
{
    /// <summary>A page of the site.</summary>
    None = 0,
    /// <summary>Shown as an installed app: its manifest's display mode, a Window Controls Overlay's title bar area.</summary>
    App = 1,
    /// <summary>With <see cref="App"/>: the host gives the window a title bar the page draws (it hit-tests the title
    /// regions); without, an app asking for the overlay is shown standalone.</summary>
    Overlay = 2,
}

/// <summary>A site's page to open (<c>lfh_site_options</c>, 88 bytes on 64-bit, host ABI 3).</summary>
[StructLayout(LayoutKind.Sequential)]
internal struct LfhSiteOptions
{
    public uint Size;
    public LfhSiteFlags Flags;
    public IntPtr Folder;
    public IntPtr Page;
    public float Width;
    public float Height;
    public IntPtr JsBridge;
    public IntPtr Capabilities;
    public uint CapabilitiesLength;
    public uint Reserved0;
    public IntPtr Reserved1, Reserved2, Reserved3, Reserved4;
}

/// <summary>An app's window (<c>lfh_app_info</c>, 40 bytes, host ABI 3).</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly record struct LfhAppInfo(
    uint Flags, uint FrameRgba, LfhRect Titlebar, float ButtonWidth, float ButtonHeight, float ControlsLeft, float ControlsRight);

/// <summary>A region of an app's title bar (<c>lfh_title_region</c>, 20 bytes, host ABI 3).</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly record struct LfhTitleRegion(LfhRect Rect, uint Kind);

/// <summary>The window as the host sees it (<c>lfh_window_state</c>, 40 bytes, host ABI 3).</summary>
[StructLayout(LayoutKind.Sequential)]
public unsafe struct LfhWindowState
{
    /// <summary><c>sizeof(lfh_window_state)</c>.</summary>
    public uint Size;
    /// <summary><c>LFH_WINDOW_*</c>: 1 maximised, 2 active, 4 the screen given.</summary>
    public uint Flags;
    /// <summary>The title bar button hovered and the one pressed (2, 3, 4; 0 none).</summary>
    public uint Hovered, Pressed;
    /// <summary>The screen it is on, CSS pixels: width, height, then the work area's x, y, width, height.</summary>
    public fixed float Screen[6];
}
