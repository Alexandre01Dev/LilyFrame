using System.Runtime.InteropServices;
using System.Text;

namespace LilyFrame.UI.Interop;

/// <summary>Host ABI 3 (H4.3): a site's live page, its scripts run by the JS bridge with what the host grants.</summary>
public sealed unsafe partial class RustHostView
{
    private sealed record SiteRequest(string Folder, string Page, float Width, float Height, string? JsBridge, string Capabilities, LfhSiteFlags Flags);

    private delegate* unmanaged[Cdecl]<uint, LfhSiteOptions*, IntPtr*, LfhStatus> _openSite;
    private delegate* unmanaged[Cdecl]<IntPtr, LfhViewInfo*, LfhStatus> _viewInfo;
    private delegate* unmanaged[Cdecl]<IntPtr, byte*, uint, uint*, LfhStatus> _title;
    private delegate* unmanaged[Cdecl]<IntPtr, HostTable*, uint, float, float, uint, float, uint, LfhStatus> _pointer;
    private delegate* unmanaged[Cdecl]<IntPtr, HostTable*, int, int, int, uint, uint*, LfhStatus> _key;
    private delegate* unmanaged[Cdecl]<IntPtr, HostTable*, uint, LfhStatus> _text;
    private delegate* unmanaged[Cdecl]<IntPtr, byte*, uint, uint*, LfhStatus> _takeNavigation;

    private void BindLive()
    {
        _openSite = (delegate* unmanaged[Cdecl]<uint, LfhSiteOptions*, IntPtr*, LfhStatus>)Export("lfh_view_open_site");
        _viewInfo = (delegate* unmanaged[Cdecl]<IntPtr, LfhViewInfo*, LfhStatus>)Export("lfh_view_info");
        _title = (delegate* unmanaged[Cdecl]<IntPtr, byte*, uint, uint*, LfhStatus>)Export("lfh_view_title");
        _pointer = (delegate* unmanaged[Cdecl]<IntPtr, HostTable*, uint, float, float, uint, float, uint, LfhStatus>)Export("lfh_view_pointer");
        _key = (delegate* unmanaged[Cdecl]<IntPtr, HostTable*, int, int, int, uint, uint*, LfhStatus>)Export("lfh_view_key");
        _text = (delegate* unmanaged[Cdecl]<IntPtr, HostTable*, uint, LfhStatus>)Export("lfh_view_text");
        _takeNavigation = (delegate* unmanaged[Cdecl]<IntPtr, byte*, uint, uint*, LfhStatus>)Export("lfh_view_take_navigation");
    }

    /// <summary>
    /// Compiles the page <paramref name="page"/> of the site in <paramref name="folder"/> (absolute) in the process for a
    /// window of <paramref name="width"/> by <paramref name="height"/> CSS pixels, its scripts run by the trusted JS bridge
    /// <paramref name="trustedAbsoluteJsBridgePath"/> (none: they do not run) with the capabilities
    /// <paramref name="capabilities"/> granted (the bridge's manifest lines, <c>capability &lt;name&gt; …</c>) and nothing
    /// else: no capability is inferred from the folder or a manifest in it.
    /// The page is compiled on the calling thread, here and again as its scripts change it: call from a thread with a
    /// large stack (<c>new Thread(start, 64 &lt;&lt; 20)</c>), as FrogLight's main thread has.
    /// </summary>
    /// <exception cref="InvalidOperationException">The page could not be opened (its status in the message:
    /// <see cref="LfhStatus.CapabilitiesRefused"/> for a declaration the library refuses).</exception>
    public static RustHostView OpenSite(
        string trustedAbsoluteLibraryPath, string folder, string page, float width, float height,
        string? trustedAbsoluteJsBridgePath = null, string capabilities = "", LfhSiteFlags flags = LfhSiteFlags.None)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(folder);
        ArgumentException.ThrowIfNullOrWhiteSpace(page);
        if (trustedAbsoluteJsBridgePath is not null && !Path.IsPathFullyQualified(trustedAbsoluteJsBridgePath))
        {
            throw new ArgumentException("Supply a trusted absolute JS bridge path.", nameof(trustedAbsoluteJsBridgePath));
        }
        return new RustHostView(trustedAbsoluteLibraryPath, folder,
            new SiteRequest(folder, page, width, height, trustedAbsoluteJsBridgePath, capabilities ?? "", flags));
    }

    private LfhStatus OpenSiteNative(SiteRequest site, IntPtr* view)
    {
        byte[] folder = Encoding.UTF8.GetBytes(site.Folder + "\0");
        byte[] page = Encoding.UTF8.GetBytes(site.Page + "\0");
        byte[] bridge = Encoding.UTF8.GetBytes((site.JsBridge ?? "") + "\0");
        byte[] capabilities = Encoding.UTF8.GetBytes(site.Capabilities);
        fixed (byte* f = folder)
        fixed (byte* p = page)
        fixed (byte* b = bridge)
        fixed (byte* c = capabilities)
        {
            LfhSiteOptions options = new()
            {
                Size = (uint)sizeof(LfhSiteOptions),
                Flags = site.Flags,
                Folder = (IntPtr)f,
                Page = (IntPtr)p,
                Width = site.Width,
                Height = site.Height,
                JsBridge = site.JsBridge is null ? IntPtr.Zero : (IntPtr)b,
                Capabilities = capabilities.Length == 0 ? IntPtr.Zero : (IntPtr)c,
                CapabilitiesLength = (uint)capabilities.Length,
            };
            return _openSite(ExpectedAbiVersion, &options, view);
        }
    }

    /// <summary>What the view is: a site's, whether its scripts run, what its page's world was granted.</summary>
    public LfhViewInfo Info
    {
        get
        {
            LfhViewInfo info = default;
            LfhStatus status = _viewInfo(Live, &info);
            return status == LfhStatus.Ok ? info : throw new InvalidOperationException($"lfh_view_info returned {status}.");
        }
    }

    /// <summary>The window's title: the page's <c>document.title</c> as a title bar may show it, else an app's name.</summary>
    public string Title => ReadText(_title, "lfh_view_title");

    /// <summary>The page of its site the page asked to go to (its path in the folder, with its query), or null.</summary>
    public string? TakeNavigation()
    {
        string page = ReadText(_takeNavigation, "lfh_view_take_navigation");
        return page.Length == 0 ? null : page;
    }

    private string ReadText(delegate* unmanaged[Cdecl]<IntPtr, byte*, uint, uint*, LfhStatus> read, string name)
    {
        uint length = 0;
        LfhStatus status = read(Live, null, 0, &length);
        if (length == 0 && status == LfhStatus.Ok)
        {
            return "";
        }
        byte[] buffer = new byte[length + 1];
        fixed (byte* p = buffer)
        {
            status = read(Live, p, (uint)buffer.Length, &length);
        }
        return status == LfhStatus.Ok
            ? Encoding.UTF8.GetString(buffer, 0, (int)length)
            : throw new InvalidOperationException($"{name} returned {status}.");
    }

    /// <summary>A pointer event (1 move, 2 down, 3 up, 4 wheel, 5 pixels) in CSS pixels; the page's scripts have it first.</summary>
    public LfhStatus Pointer(uint kind, float x, float y, uint button = 0, float notches = 0, uint mods = 0)
    {
        fixed (HostTable* host = &_host)
        {
            return _pointer(Live, host, kind, x, y, button, notches, mods);
        }
    }

    /// <summary>A key as GLFW reports it, and the character it types (0 none); true when the page's scripts took it.</summary>
    public bool Key(int key, int action, int mods, uint typed, out LfhStatus status)
    {
        uint taken = 0;
        fixed (HostTable* host = &_host)
        {
            status = _key(Live, host, key, action, mods, typed, &taken);
        }
        return taken != 0;
    }

    /// <summary>A character typed (after its key).</summary>
    public LfhStatus Text(uint codepoint)
    {
        fixed (HostTable* host = &_host)
        {
            return _text(Live, host, codepoint);
        }
    }
}
