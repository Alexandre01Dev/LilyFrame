// LilyFrame in C#: a page inside any application or engine, over the C interface of lilyframe_embed.h.
//
// Two files, this one and LilyFrameBound.cs (a page bound to the application), C# 9, netstandard2.0 and later, without
// unsafe code: a project takes the assembly, or copies both files as Unity does.
#nullable enable

using System;
using System.Collections.Generic;
using System.IO;
using System.Runtime.ExceptionServices;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

namespace LilyFrame.Embed
{
    /// <summary>What a call of the library answers.</summary>
    public enum Status : uint
    {
        Ok = 0,
        InvalidArgument = 1,
        BufferTooSmall = 2,
        Nothing = 3,
        Timeout = 4,
        InvalidView = 5,
        Unsupported = 6,
        LoadFailed = 7,
        Panic = 8,
        TooMany = 9,
        AbiMismatch = 10,
        AlreadySet = 11,
        WrongThread = 12,
        Busy = 13,
        /// <summary>The page's function that was called failed: the message says why, and where.</summary>
        CallFailed = 14,
    }

    /// <summary>A call that failed: its status, and the library's sentence about it.</summary>
    public sealed class EmbedException : Exception
    {
        public EmbedException(Status status, string message) : base(message)
        {
            Status = status;
        }

        public Status Status { get; }

        /// <summary>The failure of the call this thread has just made.</summary>
        internal static EmbedException Last(Status status)
        {
            Native.lfe_last_error(null, 0, out uint length);
            var text = new byte[checked((int)length + 1)];
            Native.lfe_last_error(text, (uint)text.Length, out _);
            return new EmbedException(status, Encoding.UTF8.GetString(text, 0, text.Length - 1));
        }
    }

    /// <summary>The order of a pixel's four bytes. Both are sRGB, premultiplied by alpha, the top row first.</summary>
    public enum PictureFormat : uint
    {
        Bgra = 0,
        Rgba = 1,
    }

    public enum ColorScheme : uint
    {
        Light = 0,
        Dark = 1,
    }

    /// <summary>What a page may reach beyond its own folder: nothing unless it is told here.</summary>
    [Flags]
    public enum Grants : uint
    {
        None = 0,
        Network = 1,
        ClipboardWrite = 2,
        /// <summary>IndexedDB kept in the data folder given to <see cref="Library.Open"/>.</summary>
        Storage = 4,
        /// <summary>A page whose logic is Froglet runs it from its folder's native library, with all of the
        /// application's powers: only for pages the application ships.</summary>
        NativeLogic = 8,
    }

    [Flags]
    public enum Modifiers : uint
    {
        None = 0,
        Shift = 1,
        Control = 2,
        Alt = 4,
        /// <summary>Command, or the Windows key.</summary>
        Super = 8,
    }

    public enum PointerButton : uint
    {
        Left = 0,
        Right = 1,
        Middle = 2,
    }

    public enum WheelUnit : uint
    {
        /// <summary>A mouse wheel's notches.</summary>
        Notches = 0,
        /// <summary>A trackpad's CSS pixels.</summary>
        Pixels = 1,
    }

    /// <summary>How a picture is had without a copy (<see cref="View.Acquire"/>).</summary>
    public enum SurfaceKind : uint
    {
        Pixels = 0,
        /// <summary>macOS: an IOSurfaceRef, always BGRA.</summary>
        IOSurface = 1,
        /// <summary>macOS: an id&lt;MTLTexture&gt; of the engine's own device.</summary>
        MetalTexture = 2,
    }

    /// <summary>A texture of the engine's that the library fills (<see cref="View.Fill"/>).</summary>
    public enum TargetKind : uint
    {
        OpenGL = 1,
        Metal = 2,
        D3D11 = 4,
    }

    public enum EventKind : uint
    {
        /// <summary>A picture is ready. Value: 1 while the page moves on its own.</summary>
        Frame = 1,
        /// <summary>The page is there. Text: its title. Value: 1 when it is there again, its files saved.</summary>
        Loaded = 2,
        /// <summary>Text: why. Or the process of a page of the web ended: its last picture stays.</summary>
        LoadFailed = 3,
        Title = 4,
        /// <summary>Text: the pointer's look as CSS names it ("default", "pointer", "text"...).</summary>
        Cursor = 5,
        /// <summary>Text: the JSON the page gave to lilyframe.postMessage.</summary>
        Message = 6,
        /// <summary>Text: the address in its site the page goes to, by itself; for a page of the web the whole
        /// address.</summary>
        Navigate = 7,
        /// <summary>Text: a web or mail address the user asked to open. The application decides.</summary>
        Open = 8,
        /// <summary>Text: what the user copied or cut, for the system's clipboard.</summary>
        Clipboard = 9,
        /// <summary>Value 1: a field is typed in, its caret is X, Y, Width, Height in CSS pixels. Value 0:
        /// none.</summary>
        Caret = 10,
        /// <summary>Text: a line of the page's console. Value: 0 log, 1 warning, 2 error.</summary>
        Console = 11,
        /// <summary>A fault ended the page; Text: which. The view can only be disposed.</summary>
        Dead = 12,
        /// <summary>The page changed a value. Text: "health=83", its name and its JSON.</summary>
        Value = 13,
        /// <summary>The page calls a function that nothing defines. Text: "use=[\"Sword\"]". Value: what
        /// <see cref="Page.AnswerJson"/> takes, 0 when the page wants no answer.</summary>
        Call = 14,
        /// <summary>Value: a call into the page whose answer is there. A <see cref="Page"/> takes it itself.</summary>
        Return = 15,
        /// <summary>What the build of a page says. Value: 1 warning, 2 error. Text: JSON with severity, code, message,
        /// file, line, column and help.</summary>
        Diagnostic = 16,
        /// <summary>Text: the address of the page of the web in the picture: show it to the user. Empty: a page of the
        /// application's own took its place. Value, bits: 1 <see cref="View.Go"/> can go back, 2 forward.</summary>
        Address = 17,
    }

    /// <summary>The user's buttons for pages of the web (<see cref="View.Go"/>).</summary>
    public enum Step : uint
    {
        Back = 1,
        Forward = 2,
        /// <summary>The page there is asked for again, also when its process ended.</summary>
        Reload = 3,
        /// <summary>The page on its way is given up; the one there stays.</summary>
        Stop = 4,
    }

    /// <summary>Something the page says. What each field means is told by its <see cref="EventKind"/>.</summary>
    public readonly struct PageEvent
    {
        internal PageEvent(in Native.Event from, string text)
        {
            Kind = from.Kind;
            Value = from.Value;
            X = from.X;
            Y = from.Y;
            Width = from.Width;
            Height = from.Height;
            Text = text;
        }

        public EventKind Kind { get; }
        public string Text { get; }
        public int Value { get; }
        public float X { get; }
        public float Y { get; }
        public float Width { get; }
        public float Height { get; }

        public override string ToString() => $"{Kind} {Value} {Text}";
    }

    /// <summary>A part of a picture, in its own pixels.</summary>
    [StructLayout(LayoutKind.Sequential)]
    public readonly struct PixelRect
    {
        public PixelRect(int x, int y, int width, int height)
        {
            X = x;
            Y = y;
            Width = width;
            Height = height;
        }

        public int X { get; }
        public int Y { get; }
        public int Width { get; }
        public int Height { get; }

        public override string ToString() => $"{X},{Y} {Width}x{Height}";
    }

    /// <summary>
    /// The picture that some memory, texture or surface of the application's holds. Keep one beside each: the next call
    /// writes only what changed since that picture. For new memory, start again from <c>default</c>.
    /// </summary>
    [StructLayout(LayoutKind.Sequential)]
    public struct Frame
    {
        private const int MAX_DIRTY = 8;
        private static readonly uint SIZE = (uint)Marshal.SizeOf<Frame>();

        private uint _size;
        private SurfaceKind _kind;
        private ulong _since;
        private IntPtr _device;
        private ulong _number;
        private int _width, _height, _stride;
        private PictureFormat _format;
        private float _scale;
        private uint _dirtyCount;
        private PixelRect _dirty0, _dirty1, _dirty2, _dirty3, _dirty4, _dirty5, _dirty6, _dirty7;
        private IntPtr _pixels;
        private IntPtr _surface;
        private ulong _token;

        /// <summary>A frame that has the picture of this number already: only a newer one is given.</summary>
        public Frame(ulong number) : this()
        {
            _number = number;
        }

        /// <summary>Larger for a later picture; 0 when there is none yet.</summary>
        public ulong Number => _number;
        public int Width => _width;
        public int Height => _height;
        /// <summary>Bytes from a row to the next.</summary>
        public int Stride => _stride;
        public PictureFormat Format => _format;
        /// <summary>The picture's pixels per CSS pixel.</summary>
        public float Scale => _scale;

        /// <summary>How many rectangles the last call changed: 1 to 8 (one, the whole picture, when its size changed).
        /// </summary>
        public int DirtyCount => (int)Math.Min(_dirtyCount, MAX_DIRTY);

        /// <summary><see cref="View.Acquire"/> of <see cref="SurfaceKind.Pixels"/>: Height rows of Stride
        /// bytes.</summary>
        public IntPtr Pixels => _pixels;
        /// <summary><see cref="View.Acquire"/> of another kind: the surface or the texture.</summary>
        public IntPtr Surface => _surface;

        /// <summary>One of the <see cref="DirtyCount"/> rectangles the last call changed.</summary>
        public PixelRect Dirty(int index)
        {
            if (index < 0 || index >= DirtyCount)
            {
                throw new ArgumentOutOfRangeException(nameof(index));
            }
            return index switch
            {
                0 => _dirty0,
                1 => _dirty1,
                2 => _dirty2,
                3 => _dirty3,
                4 => _dirty4,
                5 => _dirty5,
                6 => _dirty6,
                _ => _dirty7,
            };
        }

        /// <summary>
        /// Gives back a picture had by <see cref="View.Acquire"/>, once the graphics card has finished reading it: from
        /// any thread, also after the view's end. A frame that holds none is left as it is.
        /// </summary>
        public void Release()
        {
            if (_token == 0)
            {
                return;
            }
            Status status = Native.lfe_view_release(_token);
            _token = 0;
            _pixels = _surface = IntPtr.Zero;
            if (status != Status.Ok)
            {
                throw EmbedException.Last(status);
            }
        }

        /// <summary>What a call is given to ask for a picture newer than this one.</summary>
        internal Frame Next(int stride, SurfaceKind kind = SurfaceKind.Pixels, IntPtr device = default)
        {
            if (_token != 0)
            {
                throw new InvalidOperationException("this frame holds a picture: release it, or use another");
            }
            return new Frame { _size = SIZE, _kind = kind, _since = _number, _device = device, _stride = stride };
        }

        /// <summary>The picture is not the one the application's memory was made for, which therefore holds
        /// none.</summary>
        internal void Refuse()
        {
            _number = 0;
            _dirtyCount = 0;
        }
    }

    /// <summary>What the library can do on this machine.</summary>
    [StructLayout(LayoutKind.Sequential)]
    public struct Machine
    {
        private uint _size;
        private uint _abi;
        private uint _surfaces;
        private uint _targets;
        private uint _scripts;
        private int _maxSide;
        private long _maxPixels;
        private int _maxViews;
        private uint _web;

        internal static Machine Ask()
        {
            var machine = new Machine { _size = (uint)Marshal.SizeOf<Machine>() };
            Status status = Native.lfe_machine_info(ref machine);
            return status == Status.Ok ? machine : throw EmbedException.Last(status);
        }

        /// <summary>False: pages are shown and do not run (lilyframe_jsbridge was not found).</summary>
        public bool Scripts => _scripts != 0;
        /// <summary>False: no page of the web is shown here. <see cref="Page.Show"/> of an address says why.</summary>
        public bool Web => _web != 0;
        /// <summary>The longest side of a picture, in its pixels.</summary>
        public int MaxSide => _maxSide;
        public long MaxPixels => _maxPixels;
        public int MaxViews => _maxViews;

        public bool Has(SurfaceKind kind) => kind == SurfaceKind.Pixels || (_surfaces & (uint)kind) != 0;

        public bool Has(TargetKind kind) => (_targets & (uint)kind) != 0;
    }

    /// <summary>The native library: found, opened and told its settings once, before the first view.</summary>
    public static class Library
    {
        internal const uint ABI = 1;

        private static readonly object GATE = new object();
        private static bool _open;

        /// <summary>
        /// Opens the library. The first <see cref="View"/> does it too: call this only to give one of these.
        /// </summary>
        /// <param name="path">The library's file. Else, in this order: $LILYFRAME_EMBED, beside this assembly, beside
        /// the program, bindings/lib in LilyFrame's repository, and where the runtime itself looks (Unity's
        /// plugins).</param>
        /// <param name="scriptsLibrary">The file of lilyframe_jsbridge; else it is looked for beside the
        /// library.</param>
        /// <param name="dataFolder">Where pages granted <see cref="Grants.Storage"/> keep it; else in memory.</param>
        /// <param name="frog">Froglet's compiler, which builds the pages that changed while a program is made. Else
        /// $LILYFRAME_FROG, then the PATH's; "": none, as in a program that is shipped.</param>
        /// <param name="pageHost">The folder of the program that shows pages of the web, absolute; else <c>web</c>,
        /// beside the library.</param>
        /// <exception cref="DllNotFoundException">It is in none of these places.</exception>
        /// <exception cref="EmbedException"><see cref="Status.AlreadySet"/>: it is open already and keeps its settings,
        /// also from before Unity reloaded its scripts. Views can be made.</exception>
        public static void Open(string? path = null, string? scriptsLibrary = null, string? dataFolder = null,
            string? frog = null, string? pageHost = null)
        {
            lock (GATE)
            {
                if (_open)
                {
                    if (path != null || scriptsLibrary != null || dataFolder != null || frog != null
                        || pageHost != null)
                    {
                        throw new EmbedException(Status.AlreadySet, "the library is open already, with its settings");
                    }
                    return;
                }
                Load(path);
                uint abi = Native.lfe_abi_version();
                if (abi != ABI)
                {
                    throw new EmbedException(Status.AbiMismatch, $"lilyframe_embed is ABI {abi}, not ABI {ABI}");
                }
                Status status = scriptsLibrary == null && dataFolder == null && frog == null && pageHost == null
                    ? Status.Ok
                    : Initialize(scriptsLibrary, dataFolder, frog, pageHost);
                _open = status == Status.Ok || status == Status.AlreadySet;
                if (status != Status.Ok)
                {
                    throw EmbedException.Last(status);
                }
            }
        }

        public static string Version
        {
            get
            {
                Open();
                return Marshal.PtrToStringAnsi(Native.lfe_version()) ?? "";
            }
        }

        public static Machine Machine
        {
            get
            {
                Open();
                return Machine.Ask();
            }
        }

        private static void Load(string? path)
        {
            List<string> places = Places(path);
            string? file = places.Find(File.Exists);
            if (file != null)
            {
                Native.Load(file);
            }
            try
            {
                Native.lfe_abi_version();
            }
            catch (DllNotFoundException e)
            {
                string why = file == null
                    ? "lilyframe_embed is in none of these places, nor where the runtime looks:\n  "
                        + string.Join("\n  ", places)
                    : $"{file} was opened, but this runtime finds lilyframe_embed by its name alone: put it beside "
                        + "the program";
                throw new DllNotFoundException(why, e);
            }
        }

#if NET5_0_OR_GREATER
        [System.Diagnostics.CodeAnalysis.UnconditionalSuppressMessage("SingleFile", "IL3000",
            Justification = "A program in one file has no assembly's folder; its own is looked in as well.")]
#endif
        private static List<string> Places(string? path)
        {
            string name = RuntimeInformation.IsOSPlatform(OSPlatform.Windows) ? "lilyframe_embed.dll"
                : RuntimeInformation.IsOSPlatform(OSPlatform.OSX) ? "liblilyframe_embed.dylib"
                : "liblilyframe_embed.so";
            var places = new List<string>();
            foreach (string? told in new[] { path, Environment.GetEnvironmentVariable("LILYFRAME_EMBED") })
            {
                if (!string.IsNullOrEmpty(told))
                {
                    places.Add(Path.GetFullPath(told));
                }
            }
            string program = AppContext.BaseDirectory;
            string assembly = typeof(Library).Assembly.Location;
            string beside = assembly.Length > 0 ? Path.GetDirectoryName(assembly) ?? program : program;
            places.Add(Path.Combine(beside, name));
            if (Path.Combine(program, name) != places[places.Count - 1])
            {
                places.Add(Path.Combine(program, name));
            }
            for (DirectoryInfo? folder = new DirectoryInfo(beside); folder != null; folder = folder.Parent)
            {
                if (folder.Name == "bindings")
                {
                    places.Add(Path.Combine(folder.FullName, "lib", name));
                }
            }
            return places;
        }

        private static Status Initialize(string? scriptsLibrary, string? dataFolder, string? frog, string? pageHost)
        {
            GCHandle scripts = GCHandle.Alloc(Utf8.Name(scriptsLibrary), GCHandleType.Pinned);
            GCHandle data = GCHandle.Alloc(Utf8.Name(dataFolder), GCHandleType.Pinned);
            GCHandle compiler = GCHandle.Alloc(Utf8.Name(frog), GCHandleType.Pinned);
            GCHandle host = GCHandle.Alloc(Utf8.Name(pageHost), GCHandleType.Pinned);
            try
            {
                var options = new Native.LibraryOptions
                {
                    Size = (uint)Marshal.SizeOf<Native.LibraryOptions>(),
                    ScriptsLibrary = scripts.AddrOfPinnedObject(),
                    DataFolder = data.AddrOfPinnedObject(),
                    Frog = compiler.AddrOfPinnedObject(),
                    PageHost = host.AddrOfPinnedObject(),
                };
                return Native.lfe_init(ABI, ref options);
            }
            finally
            {
                scripts.Free();
                data.Free();
                compiler.Free();
                host.Free();
            }
        }
    }

    public static class Keys
    {
        /// <summary>
        /// A key's number by its place, named as KeyboardEvent.code names it ("KeyA", "Digit1", "Enter", "ArrowLeft"),
        /// or by the character on it ("a"); 0 for none. Made for a table built once: a toolkit's keys to these numbers.
        /// </summary>
        public static uint FromName(string code)
        {
            Library.Open();
            return Native.lfe_key_from_name(Utf8.Name(code));
        }
    }

    public sealed class ViewOptions
    {
        /// <summary>In CSS pixels.</summary>
        public int Width { get; set; } = 800;
        /// <summary>In CSS pixels.</summary>
        public int Height { get; set; } = 600;
        /// <summary>The picture's pixels per CSS pixel, 0.25 to 8.</summary>
        public float Scale { get; set; } = 1;
        /// <summary>What the page does not paint stays transparent, else white.</summary>
        public bool Transparent { get; set; }
        public bool Scripts { get; set; } = true;
        /// <summary>A thread of the library's runs the page, not <see cref="View.Update"/>: it never slows the
        /// application.</summary>
        public bool Threaded { get; set; }
        /// <summary>Development: what <see cref="Page.Show"/> opened is loaded again when its files are saved, its
        /// values kept.</summary>
        public bool Watch { get; set; }
        /// <summary>
        /// Where a watched <see cref="Page"/> tells its mistakes, those of a build as "file:line:column: message": from
        /// inside Update, Poll, a wait or a call. None: the error stream, or Unity's console.
        /// </summary>
        public Action<string>? Report { get; set; }
        public PictureFormat Format { get; set; }
        public Grants Grants { get; set; }
        public ColorScheme ColorScheme { get; set; }
        /// <summary>For a threaded view: pictures a second at most; 0: 60.</summary>
        public int MaxFps { get; set; }
        /// <summary>How many threads may draw a picture together; 0: the library's choice.</summary>
        public int DrawThreads { get; set; }

        /// <summary>
        /// There is something to poll, or a reason to update. Called from any thread, also from inside a call of this
        /// one, and once until the next Poll, Update or picture taken: it only posts to the application's own loop.
        /// What it throws comes out of the next Poll or Update.
        /// </summary>
        public Action? Wake { get; set; }
    }

    /// <summary>
    /// A page and its picture. The application runs it by calling <see cref="Update"/>, always from one thread, which
    /// is also the one that disposes it; or a thread of the library's does (<see cref="ViewOptions.Threaded"/>). All
    /// other calls may come from any thread and return at once. A call that fails throws <see cref="EmbedException"/>.
    /// </summary>
    /// <remarks>
    /// Dispose it. A threaded view that was forgotten ends with its finalizer; one the application runs cannot, since
    /// its page belongs to another thread than the finalizer's, and it stays until the program ends.
    /// </remarks>
    public class View : IDisposable
    {
        /// <summary>As many events as the library keeps for an application that does not poll.</summary>
        private protected const int KEPT = 4096;

        private static readonly Native.Wake ON_WAKE = OnWake;

        private readonly ulong _id;
        private readonly Action? _wake;
        private GCHandle _self;
        private Exception? _fault;
        private volatile bool _ended;
        private volatile string _address = "";
        /// <summary>Where <see cref="Go"/> can go, as bits: 1 back, 2 forward.</summary>
        private volatile int _ways;

        /// <summary>A view without a page yet.</summary>
        public View(ViewOptions options)
        {
            Library.Open();
            Threaded = options.Threaded;
            _wake = options.Wake;
            var native = new Native.ViewOptions
            {
                Size = (uint)Marshal.SizeOf<Native.ViewOptions>(),
                Flags = (options.Transparent ? 1u : 0) | (options.Scripts ? 0 : 2u) | (options.Threaded ? 4u : 0)
                    | (options.Watch ? 8u : 0),
                Width = options.Width,
                Height = options.Height,
                Scale = options.Scale,
                Format = options.Format,
                Grants = options.Grants,
                ColorScheme = options.ColorScheme,
                MaxFps = options.MaxFps,
                DrawThreads = options.DrawThreads,
            };
            // Weak, or a forgotten view would never be collected.
            _self = GCHandle.Alloc(this, GCHandleType.Weak);
            if (_wake != null)
            {
                native.Wake = Marshal.GetFunctionPointerForDelegate(ON_WAKE);
                native.Context = Self;
            }
            Status status = Native.lfe_view_create(Library.ABI, ref native, out _id);
            if (status != Status.Ok)
            {
                FreeSelf();
            }
            if (!Threaded || status != Status.Ok)
            {
                GC.SuppressFinalize(this);
            }
            Did(status);
        }

        ~View()
        {
            if (_id != 0 && Threaded && Native.lfe_view_destroy(_id) == Status.Ok)
            {
                FreeSelf();
            }
        }

        /// <summary>
        /// Ends the page. Twice is once. <see cref="Status.WrongThread"/> or <see cref="Status.Busy"/>: called from
        /// another thread than the page's, or from inside Wake, and the view is still there.
        /// </summary>
        public virtual void Dispose()
        {
            Status status = Native.lfe_view_destroy(_id);
            if (status == Status.InvalidView)
            {
                return;
            }
            Did(status);
            _ended = true;
            // Only now: the library will not call the application again.
            FreeSelf();
            GC.SuppressFinalize(this);
        }

        /// <summary>The view's number in the C interface, for a native plugin that calls it as well.</summary>
        public ulong Handle => _id;

        public bool Threaded { get; }

        /// <summary>It was disposed, perhaps by what it has just told.</summary>
        internal bool Ended => _ended;

        /// <summary>What the library gives back when it calls the application.</summary>
        internal IntPtr Self => GCHandle.ToIntPtr(_self);

        // ---- The page. ----

        /// <summary>The address of the page of the web in the picture, as the last <see cref="EventKind.Address"/> taken
        /// says: show it to the user. Empty for a page of the application's own.</summary>
        public string Address => _address;

        /// <summary>Whether <see cref="Go"/> has a page of the web to go back to. It changes with <see cref="Address"/>.
        /// </summary>
        public bool CanGoBack => (_ways & 1) != 0;

        /// <summary>The same, forward.</summary>
        public bool CanGoForward => (_ways & 2) != 0;

        /// <summary>Goes to another page of the web, as the user's buttons do. How it went is told later, as for any
        /// page.</summary>
        /// <returns>False when there is nowhere to go.</returns>
        public bool Go(Step where) => Did(Native.lfe_view_go(_id, where));

        /// <summary>Shows a page of a folder, which is all of the disk that it reads.</summary>
        /// <param name="folder">Absolute.</param>
        /// <param name="page">"index.html", "docs/a.html?x=1#y".</param>
        /// <remarks>How it went, for the last one asked for, is told later: <see cref="EventKind.Loaded"/> or
        /// <see cref="EventKind.LoadFailed"/>.</remarks>
        public void LoadFolder(string folder, string page = "index.html")
        {
            Did(Native.lfe_view_load_folder(_id, Utf8.Name(folder), Utf8.Name(page)));
            Left();
        }

        /// <summary>Shows an HTML file; its own folder is the site.</summary>
        /// <param name="path">Absolute.</param>
        public void LoadFile(string path)
        {
            Did(Native.lfe_view_load_file(_id, Utf8.Name(path)));
            Left();
        }

        /// <summary>Shows a page given as text, which has no folder.</summary>
        public void LoadHtml(string html)
        {
            byte[] text = Utf8.Bytes(html, out uint length);
            Did(Native.lfe_view_load_html(_id, text, length));
            Left();
        }

        /// <summary>
        /// The page's turn, on this thread: what was asked since the last one, its scripts, its timers, a new picture.
        /// </summary>
        /// <param name="next">In how many seconds it wants its next turn: 0 at once, below 0 when only input or Wake
        /// will change it. An engine that updates at each frame has no use for it.</param>
        /// <returns>Whether it drew a new picture. (A wait and a call into the page draw too: what CopyPixels answers
        /// says whether the application has the newest.)</returns>
        public virtual bool Update(out double next)
        {
            ThrowFault();
            return Did(Native.lfe_view_update(_id, out next));
        }

        /// <summary>Takes the oldest thing the page said; false when there is none.</summary>
        /// <remarks>What the application says goes to the page whose <see cref="EventKind.Address"/> it took last: do what
        /// an event asks for before the next one is taken. A threaded page may never stop: a loop over this has an end of
        /// its own, as <see cref="Poll(Action{PageEvent})"/> has.</remarks>
        public virtual bool Poll(out PageEvent pageEvent) => Take(out pageEvent);

        /// <summary>Gives all that the page said, in order. <paramref name="handle"/> may dispose the view.</summary>
        /// <remarks>A threaded page may say more meanwhile, and one that never stops would hold the application here: what
        /// comes after 4096 events waits for the next call, for which this one wakes the application.</remarks>
        public void Poll(Action<PageEvent> handle)
        {
            for (int left = KEPT; !_ended && Poll(out PageEvent pageEvent); left--)
            {
                handle(pageEvent);
                if (left == 1)
                {
                    _wake?.Invoke();
                    return;
                }
            }
        }

        /// <summary>
        /// Waits until the page asked for last is there and drawn: for tests and captures, not for an engine's loop.
        /// </summary>
        /// <returns>False when the time has passed.</returns>
        /// <exception cref="EmbedException"><see cref="Status.LoadFailed"/>: it could not be loaded.</exception>
        public virtual bool WaitLoaded(int milliseconds) =>
            Did(Native.lfe_view_wait(_id, 1, checked((uint)milliseconds)));

        /// <summary>As <see cref="WaitLoaded"/>, and until nothing more is about to change the picture.</summary>
        public virtual bool WaitIdle(int milliseconds) =>
            Did(Native.lfe_view_wait(_id, 2, checked((uint)milliseconds)));

        /// <summary>The view's size, in CSS pixels. The picture of that size comes with the page's next turn.</summary>
        public void Resize(int width, int height, float scale) =>
            Did(Native.lfe_view_resize(_id, width, height, scale));

        /// <summary>Whether the keyboard is the page's.</summary>
        public void SetFocused(bool focused) => Did(Native.lfe_view_focus(_id, focused ? 1u : 0));

        /// <summary>Hidden, a page draws nothing and its animations wait.</summary>
        public void SetVisible(bool visible) => Did(Native.lfe_view_visible(_id, visible ? 1u : 0));

        public void SetColorScheme(ColorScheme scheme) => Did(Native.lfe_view_color_scheme(_id, scheme));

        /// <summary>JSON for the page's lilyframe.onmessage.</summary>
        public void Post(string json)
        {
            byte[] text = Utf8.Bytes(json, out uint length);
            Did(Native.lfe_view_post(_id, text, length));
        }

        // ---- Its picture. ----

        /// <summary>
        /// Copies what changed since the picture <paramref name="frame"/> names into an array of the picture's exact
        /// size, without a gap between its rows. Another array is made when that size changes: start with an empty one.
        /// </summary>
        /// <returns>False when the array has the newest picture already.</returns>
        public bool CopyPixels(ref byte[] pixels, ref Frame frame)
        {
            while (true)
            {
                Frame next = frame.Next(0);
                Status status = Native.lfe_view_copy_pixels(_id, ref next, pixels, (ulong)pixels.Length);
                if (status != Status.BufferTooSmall && !Did(status))
                {
                    return false;
                }
                frame = next;
                int size = checked(frame.Stride * frame.Height);
                if (status == Status.Ok && pixels.Length == size)
                {
                    return true;
                }
                pixels = new byte[size];
                frame = default;
            }
        }

        /// <summary>
        /// Copies what changed since the picture <paramref name="frame"/> names into an image of the application's: a
        /// locked bitmap, a mapped buffer, a texture's memory.
        /// </summary>
        /// <param name="pixels">The image's first row: <paramref name="height"/> rows of <paramref name="stride"/>
        /// bytes.</param>
        /// <param name="width">The image's width in pixels.</param>
        /// <param name="height">The image's height in pixels.</param>
        /// <param name="stride">Bytes from a row to the next; 0: width * 4.</param>
        /// <param name="frame">The picture the image holds; <c>default</c> for a new image.</param>
        /// <returns>
        /// <see cref="Status.Ok"/>: the image holds the newest picture, and the frame says which rectangles changed.
        /// <see cref="Status.Nothing"/>: it did already.
        /// <see cref="Status.BufferTooSmall"/>: the picture is of another size, larger or smaller, that the frame
        /// tells: make an image of that size and call again.
        /// </returns>
        public Status CopyPixels(IntPtr pixels, int width, int height, int stride, ref Frame frame)
        {
            if (width < 0 || height < 0 || stride < 0)
            {
                throw new ArgumentOutOfRangeException(nameof(width), "an image's sizes are not negative");
            }
            int row = stride == 0 ? checked(width * 4) : stride;
            Frame next = frame.Next(row);
            Status status = Native.lfe_view_copy_pixels(_id, ref next, pixels, (ulong)row * (ulong)height);
            return Sized(status, next, width, height, ref frame);
        }

        /// <summary>
        /// Writes what changed since the picture <paramref name="frame"/> names into a texture the engine made, 8 bits
        /// a channel in the view's format. Call it where the engine may use its graphics: OpenGL's context is current
        /// on this thread; D3D11's immediate context belongs to it; no command buffer still reads a Metal texture.
        /// </summary>
        /// <param name="kind">Which graphics interface.</param>
        /// <param name="texture">An OpenGL name, an id&lt;MTLTexture&gt; or an ID3D11Texture2D*.</param>
        /// <param name="width">The texture's width in pixels.</param>
        /// <param name="height">The texture's height in pixels.</param>
        /// <param name="frame">The picture the texture holds; <c>default</c> for a new texture.</param>
        /// <param name="context">D3D11: the immediate ID3D11DeviceContext*.</param>
        /// <param name="getProcAddress">OpenGL: a C function that finds the others by name; none: macOS's own.</param>
        /// <returns>As <see cref="CopyPixels(IntPtr, int, int, int, ref Frame)"/>.</returns>
        public Status Fill(TargetKind kind, IntPtr texture, int width, int height, ref Frame frame,
            IntPtr context = default, IntPtr getProcAddress = default)
        {
            var target = new Native.Target
            {
                Size = (uint)Marshal.SizeOf<Native.Target>(),
                Kind = kind,
                Width = width,
                Height = height,
                Texture = (ulong)texture.ToInt64(),
                Context = context,
                GetProcAddress = getProcAddress,
            };
            Frame next = frame.Next(0);
            return Sized(Native.lfe_view_fill(_id, ref target, ref next), next, width, height, ref frame);
        }

        /// <summary>
        /// The newest picture without a copy, whole and never changed until <see cref="Frame.Release"/>. Hold one or
        /// two at a time; past four it is <see cref="Status.TooMany"/>.
        /// </summary>
        /// <param name="kind">In what form.</param>
        /// <param name="frame">Names the picture the application has already, and gets the new one. To hold two, take
        /// another: <c>new Frame(held.Number)</c>.</param>
        /// <param name="metalDevice">For <see cref="SurfaceKind.MetalTexture"/>: the engine's
        /// id&lt;MTLDevice&gt;.</param>
        /// <returns>False when there is none newer.</returns>
        public bool Acquire(SurfaceKind kind, ref Frame frame, IntPtr metalDevice = default)
        {
            Frame next = frame.Next(0, kind, metalDevice);
            if (!Did(Native.lfe_view_acquire(_id, ref next)))
            {
                return false;
            }
            frame = next;
            return true;
        }

        /// <summary>The opacity of the last picture at a point in CSS pixels, 0 to 255. For a page over a scene: the
        /// pointer is the page's where it is not 0.</summary>
        public byte AlphaAt(float x, float y)
        {
            Did(Native.lfe_view_alpha_at(_id, x, y, out uint alpha));
            return (byte)alpha;
        }

        // ---- What the user does. Places are in CSS pixels from the page's top left corner. ----

        public void PointerMove(float x, float y, Modifiers modifiers = Modifiers.None) =>
            Did(Native.lfe_view_pointer(_id, 1, x, y, PointerButton.Left, modifiers));

        public void PointerDown(float x, float y, PointerButton button = PointerButton.Left,
            Modifiers modifiers = Modifiers.None) => Did(Native.lfe_view_pointer(_id, 2, x, y, button, modifiers));

        public void PointerUp(float x, float y, PointerButton button = PointerButton.Left,
            Modifiers modifiers = Modifiers.None) => Did(Native.lfe_view_pointer(_id, 3, x, y, button, modifiers));

        /// <summary>The pointer left the view: nothing is hovered.</summary>
        public void PointerLeave() => Did(Native.lfe_view_pointer(_id, 4, 0, 0, PointerButton.Left, Modifiers.None));

        /// <summary>Positive <paramref name="dy"/>: towards the page's end; positive <paramref name="dx"/>: its right.
        /// </summary>
        public void Wheel(float x, float y, float dx, float dy, WheelUnit unit = WheelUnit.Notches,
            Modifiers modifiers = Modifiers.None) => Did(Native.lfe_view_wheel(_id, x, y, dx, dy, unit, modifiers));

        /// <param name="key">From <see cref="Keys.FromName"/>; 0 when it is not known.</param>
        /// <param name="modifiers">The modifier keys held.</param>
        /// <param name="text">What the key types; with Control or Command held, its letter ("c"). None when the toolkit
        /// gives the text apart: <see cref="Text"/>.</param>
        /// <param name="repeat">The key is held down.</param>
        public void KeyDown(uint key, Modifiers modifiers = Modifiers.None, string? text = null, bool repeat = false)
        {
            byte[]? bytes = text == null ? null : Utf8.Bytes(text, out _);
            Did(Native.lfe_view_key(_id, repeat ? 2u : 1u, key, modifiers, bytes));
        }

        public void KeyUp(uint key, Modifiers modifiers = Modifiers.None) =>
            Did(Native.lfe_view_key(_id, 0, key, modifiers, null));

        /// <summary>Text typed or dictated, without a key; it takes the place of a composition.</summary>
        public void Text(string text)
        {
            byte[] bytes = Utf8.Bytes(text, out uint length);
            Did(Native.lfe_view_text(_id, bytes, length));
        }

        /// <summary>An input method's text, not final yet, the caret at its end; an empty one takes it away.</summary>
        public void Compose(string text) => Compose(text, text.Length, text.Length);

        /// <summary>As <see cref="Compose(string)"/>, with the part of it that is selected.</summary>
        /// <param name="text">What is composed.</param>
        /// <param name="start">The selection's start, in chars of the text.</param>
        /// <param name="end">Its end, in chars of the text.</param>
        public void Compose(string text, int start, int end)
        {
            byte[] bytes = Utf8.Bytes(text, out uint length);
            Did(Native.lfe_view_compose(_id, bytes, length, Utf8.Offset(text, start), Utf8.Offset(text, end)));
        }

        /// <summary>
        /// The text the next paste takes. The library never reads the system's clipboard: give it when the user asks to
        /// paste, before the paste key.
        /// </summary>
        public void SetClipboard(string text)
        {
            byte[] bytes = Utf8.Bytes(text, out uint length);
            Did(Native.lfe_view_clipboard(_id, bytes, length));
        }

        // ---- Inside. ----

#if UNITY_5_3_OR_NEWER
        [AOT.MonoPInvokeCallback(typeof(Native.Wake))]
#endif
        private static void OnWake(IntPtr context, ulong id)
        {
            var view = GCHandle.FromIntPtr(context).Target as View;
            try
            {
                view?._wake?.Invoke();
            }
            catch (Exception e)
            {
                // No exception may cross the library's own frames: the application gets it at its next Poll or Update.
                view!._fault = e;
            }
        }

        /// <summary>Another page is asked for: nothing more comes from the site that was there.</summary>
        private protected virtual void Left()
        {
        }

        /// <summary>Takes the library's oldest event. <paramref name="butAddress"/>: unless it tells the address of a page of
        /// the web, which stays.</summary>
        private protected bool Take(out PageEvent pageEvent, bool butAddress = false)
        {
            ThrowFault();
            byte[] text = Utf8.Buffer(0);
            // (Without room, an event that has a text is seen and stays.)
            int room = butAddress ? 0 : text.Length;
            while (true)
            {
                var native = new Native.Event { Size = Native.EVENT_SIZE };
                Status status = Native.lfe_view_poll(_id, ref native, text, (uint)room);
                if (status == Status.BufferTooSmall && !(butAddress && native.Kind == EventKind.Address))
                {
                    text = Utf8.Buffer(checked((int)native.TextLength + 1));
                    room = text.Length;
                    continue;
                }
                if (status == Status.BufferTooSmall || !Did(status))
                {
                    pageEvent = default;
                    return false;
                }
                pageEvent = new PageEvent(native, Encoding.UTF8.GetString(text, 0, checked((int)native.TextLength)));
                if (pageEvent.Kind == EventKind.Address)
                {
                    _address = pageEvent.Text;
                    _ways = pageEvent.Value;
                }
                return true;
            }
        }

        private void ThrowFault()
        {
            if (_fault != null && Interlocked.Exchange(ref _fault, null) is Exception fault)
            {
                ExceptionDispatchInfo.Capture(fault).Throw();
            }
        }

        /// <summary>Whether a call did what was asked; false when there was nothing to do, or no time left.</summary>
        internal bool Did(Status status)
        {
            // The finalizer of a view in its last call waits for the end of that call.
            GC.KeepAlive(this);
            if (status == Status.Ok)
            {
                return true;
            }
            if (status == Status.Nothing || status == Status.Timeout)
            {
                return false;
            }
            throw EmbedException.Last(status);
        }

        /// <summary>The answer about an image of a fixed size, and the frame that goes with it.</summary>
        private Status Sized(Status status, in Frame next, int width, int height, ref Frame frame)
        {
            if (status != Status.BufferTooSmall && !Did(status))
            {
                return status;
            }
            frame = next;
            if (status == Status.Ok && (frame.Width != width || frame.Height != height))
            {
                frame.Refuse();
                return Status.BufferTooSmall;
            }
            return status;
        }

        private void FreeSelf()
        {
            if (_self.IsAllocated)
            {
                _self.Free();
            }
        }
    }

    /// <summary>
    /// Texts to and from the library. Each of its functions copies what it is given before it returns, so that one
    /// buffer a thread serves them all, and a key or a message leaves no garbage.
    /// </summary>
    internal static class Utf8
    {
        private const int KEPT = 32 * 1024;

        /// <summary>The longest name the library takes, in characters.</summary>
        private const int NAME = 256;

        [ThreadStatic]
        private static byte[]? _kept;
        [ThreadStatic]
        private static byte[]? _name;

        public static byte[] Buffer(int size) => size > KEPT ? new byte[size] : (_kept ??= new byte[KEPT]);

        /// <summary>The text, a NUL after it, and its length without the NUL.</summary>
        public static byte[] Bytes(string text, out uint length)
        {
            byte[] bytes = Buffer(Encoding.UTF8.GetByteCount(text) + 1);
            int count = Encoding.UTF8.GetBytes(text, 0, text.Length, bytes, 0);
            bytes[count] = 0;
            length = (uint)count;
            return bytes;
        }

        /// <summary>A path or a name with a NUL after it, by which the library knows its end: one inside would cut it.
        /// </summary>
        public static byte[]? Name(string? name)
        {
            if (name == null)
            {
                return null;
            }
            Whole(name);
            return Encoding.UTF8.GetBytes(name + "\0");
        }

        /// <summary>
        /// The name of a value or a function, in a buffer of its own beside the text that goes with it: a value set at
        /// each frame leaves no garbage.
        /// </summary>
        public static byte[] Key(string name)
        {
            if (name.Length > NAME)
            {
                return Name(name)!;
            }
            Whole(name);
            byte[] bytes = _name ??= new byte[Encoding.UTF8.GetMaxByteCount(NAME) + 1];
            bytes[Encoding.UTF8.GetBytes(name, 0, name.Length, bytes, 0)] = 0;
            return bytes;
        }

        private static void Whole(string name)
        {
            if (name.IndexOf('\0') >= 0)
            {
                throw new ArgumentException("a path or a name holds a NUL character", nameof(name));
            }
        }

        /// <summary>A text of the library's, which ends with a NUL.</summary>
        public static string Read(IntPtr text)
        {
            int length = 0;
            while (text != IntPtr.Zero && Marshal.ReadByte(text, length) != 0)
            {
                length++;
            }
            return Read(text, (uint)length);
        }

        /// <summary>A text of the library's, by its length in bytes.</summary>
        public static string Read(IntPtr text, uint length)
        {
            if (text == IntPtr.Zero || length == 0)
            {
                return "";
            }
            int size = checked((int)length);
            byte[] bytes = Buffer(size);
            Marshal.Copy(text, bytes, 0, size);
            return Encoding.UTF8.GetString(bytes, 0, size);
        }

        /// <summary>A place in a text, given in chars, in the library's bytes: never inside a character.</summary>
        public static uint Offset(string text, int chars)
        {
            if (chars > 0 && chars < text.Length && char.IsSurrogatePair(text, chars - 1))
            {
                chars--;
            }
            return (uint)Encoding.UTF8.GetByteCount(text.Substring(0, chars));
        }
    }

    /// <summary>The functions and structures of lilyframe_embed.h, as they are there.</summary>
    internal static class Native
    {
        private const string LIBRARY = "lilyframe_embed";

        public static readonly uint EVENT_SIZE = (uint)Marshal.SizeOf<Event>();

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate void Wake(IntPtr context, ulong view);

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate void Function(IntPtr context, IntPtr name, IntPtr arguments, uint length, IntPtr reply);

        [StructLayout(LayoutKind.Sequential)]
        public struct LibraryOptions
        {
            public uint Size, Flags;
            public IntPtr ScriptsLibrary, DataFolder, Frog, PageHost;
            public IntPtr Reserved0, Reserved1, Reserved2;
        }

        [StructLayout(LayoutKind.Sequential)]
        public struct ViewOptions
        {
            public uint Size, Flags;
            public int Width, Height;
            public float Scale;
            public PictureFormat Format;
            public Grants Grants;
            public ColorScheme ColorScheme;
            public int MaxFps, DrawThreads;
            public IntPtr Wake, Context;
            public IntPtr Reserved0, Reserved1, Reserved2, Reserved3;
        }

        [StructLayout(LayoutKind.Sequential)]
        public struct Source
        {
            public IntPtr Name, Text;
            public uint Length, Reserved;
        }

        [StructLayout(LayoutKind.Sequential)]
        public struct Target
        {
            public uint Size;
            public TargetKind Kind;
            public int Width, Height;
            public ulong Texture;
            public IntPtr Context, GetProcAddress;
            public IntPtr Reserved0, Reserved1, Reserved2;
        }

        [StructLayout(LayoutKind.Sequential)]
        public struct Event
        {
            public uint Size;
            public EventKind Kind;
            public int Value;
            public float X, Y, Width, Height;
            public uint TextLength;
        }

#if NET5_0_OR_GREATER
        private static IntPtr _library;

        static Native() => NativeLibrary.SetDllImportResolver(typeof(Native).Assembly,
            (name, _, _) => name == LIBRARY ? _library : IntPtr.Zero);

        public static void Load(string file) => _library = NativeLibrary.Load(file);
#else
        /// <summary>
        /// This runtime finds a library by its name alone, but the system answers with one of that name that is open
        /// already.
        /// </summary>
        public static void Load(string file)
        {
            const int NOW = 2;
            IntPtr library = RuntimeInformation.IsOSPlatform(OSPlatform.Windows) ? LoadLibraryW(file)
                : RuntimeInformation.IsOSPlatform(OSPlatform.OSX) ? dlopen(file, NOW)
                : dlopen_linux(file, NOW);
            if (library == IntPtr.Zero)
            {
                throw new DllNotFoundException($"{file} could not be opened: is it of this system and processor?");
            }
        }

        [DllImport("kernel32", CharSet = CharSet.Unicode, ExactSpelling = true)]
        private static extern IntPtr LoadLibraryW(string file);

        [DllImport("libdl", CharSet = CharSet.Ansi)]
        private static extern IntPtr dlopen(string file, int mode);

        [DllImport("libdl.so.2", CharSet = CharSet.Ansi, EntryPoint = "dlopen")]
        private static extern IntPtr dlopen_linux(string file, int mode);
#endif

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern uint lfe_abi_version();

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern IntPtr lfe_version();

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_last_error(byte[]? buffer, uint capacity, out uint length);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_init(uint abi, ref LibraryOptions options);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_machine_info(ref Machine machine);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_create(uint abi, ref ViewOptions options, out ulong view);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_destroy(ulong view);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_load_folder(ulong view, byte[]? folder, byte[]? page);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_load_file(ulong view, byte[]? path);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_load_html(ulong view, byte[] html, uint length);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_update(ulong view, out double wake);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_resize(ulong view, int width, int height, float scale);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_focus(ulong view, uint focused);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_visible(ulong view, uint visible);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_color_scheme(ulong view, ColorScheme scheme);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_copy_pixels(ulong view, ref Frame frame, byte[] pixels, ulong capacity);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_copy_pixels(ulong view, ref Frame frame, IntPtr pixels, ulong capacity);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_acquire(ulong view, ref Frame frame);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_release(ulong token);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_fill(ulong view, ref Target target, ref Frame frame);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_alpha_at(ulong view, float x, float y, out uint alpha);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_poll(ulong view, ref Event pageEvent, byte[] text, uint capacity);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_wait(ulong view, uint what, uint milliseconds);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_pointer(ulong view, uint kind, float x, float y, PointerButton button,
            Modifiers modifiers);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_wheel(ulong view, float x, float y, float dx, float dy, WheelUnit unit,
            Modifiers modifiers);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_key(ulong view, uint action, uint key, Modifiers modifiers, byte[]? text);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_text(ulong view, byte[] text, uint length);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_compose(ulong view, byte[] text, uint length, uint start, uint end);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_clipboard(ulong view, byte[] text, uint length);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern uint lfe_key_from_name(byte[]? name);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_post(ulong view, byte[] json, uint length);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_open(ulong view, byte[]? path);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_open_sources(ulong view, Source[] sources, uint count);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_set(ulong view, byte[] name, byte[] json, uint length);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_set_int(ulong view, byte[] name, long value);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_set_number(ulong view, byte[] name, double value);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_set_bool(ulong view, byte[] name, uint value);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_set_text(ulong view, byte[] name, byte[] text, uint length);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_get(ulong view, byte[] name, byte[] json, uint capacity,
            out uint length);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_call(ulong view, byte[] function, byte[] arguments, uint length,
            out uint call);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_call(ulong view, byte[] function, byte[] arguments, uint length,
            IntPtr noCall);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_result(ulong view, uint call, uint milliseconds, byte[] json,
            uint capacity, out uint length);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_define(ulong view, byte[] name, Function? function, IntPtr context);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_reply_json(IntPtr reply, byte[] json, uint length);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_reply_error(IntPtr reply, byte[]? why);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_reply_later(IntPtr reply, out uint ask);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_answer(ulong view, uint ask, byte[]? json, uint length, byte[]? error);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_style(ulong view, byte[] name, byte[]? value);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_allow(ulong view, byte[]? origin, byte[]? functions, byte[]? values);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_run(ulong view, byte[]? origin, byte[] script, uint length, out uint call);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_go(ulong view, Step where);

        [DllImport(LIBRARY, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern Status lfe_view_describe(ulong view, byte[] json, uint capacity, out uint length);
    }
}
