using System.Runtime.InteropServices;

namespace LilyFrame.UI.Interop;

public sealed unsafe partial class RustHostView
{
    /// <summary>Lays the page out in the given box and draws a frame; the spans below then hold it until the next one.</summary>
    /// <exception cref="ObjectDisposedException">This view has been disposed.</exception>
    public LfhStatus Frame(float x, float y, float width, float height, float scale)
    {
        IntPtr view = Live;
        uint items = 0, clips = 0;
        LfhStatus status;
        fixed (HostTable* host = &_host)
        {
            status = _frame(view, host, x, y, width, height, scale, &items, &clips);
        }
        (_itemCount, _clipCount) = (items, clips);
        _rendered = false;
        LfhFrameInfo info = default;
        _info(view, &info);
        _frameInfo = info;
        return status;
    }

    /// <summary>The last frame's flags and table sizes.</summary>
    public LfhFrameInfo FrameInfo => _frameInfo;

    /// <summary>The last frame's items, valid until the next frame or <see cref="Dispose"/>.</summary>
    public ReadOnlySpan<LfhDrawItem> Items => Rendered ? new((void*)_lastFrame.Items, (int)_lastFrame.ItemCount) : new(_items(Live), (int)_itemCount);

    /// <summary>The last frame's clips.</summary>
    public ReadOnlySpan<LfhRect> Clips => Rendered ? new((void*)_lastFrame.Clips, (int)_lastFrame.ClipCount) : new(_clips(Live), (int)_clipCount);

    /// <summary>The last frame's matrices (an item's <see cref="LfhDrawItem.Matrix"/> is 1 + an index into them).</summary>
    public ReadOnlySpan<LfhMatrix> Matrices => Rendered ? new((void*)_lastFrame.Matrices, (int)_lastFrame.MatrixCount) : new(_matrices(Live), (int)_frameInfo.MatrixCount);

    /// <summary>The last frame's filters (a layer's or backdrop's <see cref="LfhDrawItem.Texture"/> is 1 + an index).</summary>
    public ReadOnlySpan<LfhFilter> Filters => Rendered ? new((void*)_lastFrame.Filters, (int)_lastFrame.FilterCount) : new(_filters(Live), (int)_frameInfo.FilterCount);

    /// <summary>The last frame's filter steps, one filter's after another.</summary>
    public ReadOnlySpan<LfhFilterOp> FilterOps => Rendered ? new((void*)_lastFrame.FilterOps, (int)_lastFrame.FilterOpCount) : new(_filterOps(Live), (int)_frameInfo.FilterOpCount);

    private IntPtr Live => _view != IntPtr.Zero ? _view : throw new ObjectDisposedException(nameof(RustHostView));

    /// <summary>Whether the last frame came from <see cref="Render"/>; throws once disposed (its tables are gone).</summary>
    private bool Rendered => Live != IntPtr.Zero && _rendered;

    private IntPtr Export(string name) =>
        NativeLibrary.TryGetExport(_module, name, out IntPtr address)
            ? address
            : throw new EntryPointNotFoundException($"The LilyFrame host library is missing export '{name}'.");

    /// <summary>Closes the page and releases the library.</summary>
    public void Dispose()
    {
        if (_view == IntPtr.Zero)
        {
            return;
        }
        _ = _destroy(_view);
        _view = IntPtr.Zero;
        if (_self.IsAllocated)
        {
            _self.Free();
        }
        NativeLibrary.Free(_module);
    }
}
