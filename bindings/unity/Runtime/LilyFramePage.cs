using System;
using System.Collections.Generic;
using System.Threading;
using LilyFrame.Embed;
using Unity.Collections.LowLevel.Unsafe;
using UnityEngine;
using UnityEngine.Events;

namespace LilyFrame
{
    /// <summary>
    /// A page in Froglet or HTML, bound to the game, and its picture, a texture kept up to date; or a page of the web,
    /// by its address, which has nothing of the game's but what <see cref="Sites"/> or Page.Allow gives its site.
    /// <see cref="LilyFrameRawImage"/> shows it in a Canvas, <see cref="LilyFrameMesh"/> on a mesh. The page opens
    /// when the component is first enabled, before the Start of any script, is hidden while it is disabled, and ends
    /// with it.
    /// Everything here is for Unity's main thread.
    /// </summary>
    /// <remarks>
    /// The texture's first row is the page's top, so that Unity shows it upside down, and its colours are sRGB,
    /// premultiplied by alpha as they are stored: show it with the two shaders of this package.
    /// </remarks>
    [AddComponentMenu("LilyFrame/LilyFrame Page")]
    [DefaultExecutionOrder(-100)]
    [DisallowMultipleComponent]
    public sealed class LilyFramePage : MonoBehaviour
    {
        /// <summary>A page that talks without end waits for the next frame.</summary>
        private const int MAX_EVENTS = 256;
        private const int MAX_LINE = 1000;

        [Header("The page")]
        [Tooltip("A .fletx or .html file, or a folder. \"ui/hud.fletx\" is in Assets/StreamingAssets, which a build "
            + "holds. In the editor \"Assets/UI/hud.fletx\" opens too. A whole path is taken as it is, and so is an "
            + "address, \"https://example.com\".")]
        public string File = "";
        [Tooltip("In the editor, a page whose files are saved is loaded again, with its values. A mistake in them is "
            + "told in the Console, with its file, line and column.")]
        public bool Watch = true;

        [Header("Its size")]
        [Tooltip("In CSS pixels. LilyFrameRawImage sets it from its rectangle.")]
        [Min(1)] public int Width = 800;
        [Min(1)] public int Height = 600;
        [Tooltip("The texture's pixels per CSS pixel.")]
        [Range(0.25f, 8)] public float Scale = 1;

        [Header("Read when it opens")]
        [Tooltip("What the page does not paint stays transparent, else white.")]
        public bool Transparent;
        [Tooltip("The page runs on a thread of its own and never slows a frame. The functions given to it run there "
            + "too, where Unity's objects cannot be used. Else it all runs on the main thread, in LateUpdate.")]
        public bool Threaded;
        public bool Scripts = true;
        public ColorScheme ColorScheme;
        [Tooltip("What the page may reach beyond its folder.")]
        public Grants Grants;
        [Tooltip("What sites of the web have of the game. Any other has nothing.")]
        public List<LilyFrameSite> Sites = new List<LilyFrameSite>();

        [Header("When the page changes a value")]
        public List<LilyFrameValue> Values = new List<LilyFrameValue>();

        [Header("When a page of the web is shown")]
        [Tooltip("The address of the page in the picture, for a Text: the user sees by it whose page this is. Empty "
            + "for a page of the game's own. Told too when only CanGoBack or CanGoForward changed.")]
        public UnityEvent<string> AddressChanged = new UnityEvent<string>();

        private Frame _picture;
        private (int, int, float) _size;

        /// <summary>What the library does on this machine, asked at any time: `LilyFramePage.Machine.Web` says whether pages
        /// of the web are shown. (Library.Machine finds the package's library only once a page was opened.)</summary>
        public static Machine Machine
        {
            get
            {
                LilyFramePlugin.Open();
                return Library.Machine;
            }
        }

        /// <summary>All that the page says, in order.</summary>
        public event Action<PageEvent> Said;

        /// <summary>The page itself: its values, functions and styles. Null while none is open.</summary>
        public Page Page { get; private set; }

        /// <summary>The page's picture, always the same object, whatever its size. Null while none is open.</summary>
        public Texture2D Texture { get; private set; }

        /// <summary>The address of the page of the web in the picture; empty for a page of the game's own.</summary>
        public string Address => Page?.Address ?? "";

        /// <summary>Whether <see cref="GoBack"/> has a use, for the user's button: <see cref="AddressChanged"/> tells when
        /// it changes.</summary>
        public bool CanGoBack => Page?.CanGoBack ?? false;

        /// <summary>The same of <see cref="GoForward"/>.</summary>
        public bool CanGoForward => Page?.CanGoForward ?? false;

        /// <summary>Shows another page, now or when the component is enabled.</summary>
        /// <param name="file">As for <see cref="File"/>.</param>
        /// <exception cref="EmbedException">Why it cannot be shown.</exception>
        public void Show(string file)
        {
            File = file;
            Page?.Show(LilyFrameFiles.PathOf(file));
        }

        // For the On Click of the user's buttons, in the inspector. (Page.Go says whether there was somewhere to go.)

        public void GoBack() => Page?.Go(Step.Back);

        public void GoForward() => Page?.Go(Step.Forward);

        public void Reload() => Page?.Go(Step.Reload);

        /// <summary>Gives up the page on its way: the one there stays.</summary>
        public void Stop() => Page?.Go(Step.Stop);

        private void OnEnable()
        {
            if (Page == null)
            {
                Open();
            }
            else
            {
                Page.SetVisible(true);
            }
        }

        private void OnDisable() => Page?.SetVisible(false);

        private void OnDestroy() => Close();

        private void Open()
        {
            LilyFramePlugin.Open();
            _size = (Width, Height, Scale);
            Page = new Page(new ViewOptions
            {
                Width = Width,
                Height = Height,
                Scale = Scale,
                Transparent = Transparent,
                Threaded = Threaded,
                Scripts = Scripts,
                ColorScheme = ColorScheme,
                Grants = Grants,
                Watch = Watch && Application.isEditor,
                Report = text => Debug.LogError($"LilyFrame: {Line(text)}", this),
            });
            Page.ValueChanged += Changed;
            // From here on what a site says waits for LateUpdate, also when a Start calls it before the first one.
            Page.Poll(out _);
#if UNITY_EDITOR
            // Unity reloads its scripts without destroying their objects: nothing may outlive them in the library.
            UnityEditor.AssemblyReloadEvents.beforeAssemblyReload += Close;
#endif
            // "linear" only means that Unity leaves the colours as they are: the shaders decode them.
            Texture = new Texture2D(1, 1, TextureFormat.BGRA32, false, true)
            {
                name = "LilyFrame page",
                hideFlags = HideFlags.HideAndDontSave,
                wrapMode = TextureWrapMode.Clamp,
            };
            Texture.SetPixel(0, 0, Color.clear);
            Texture.Apply(false, false);
            _picture = default;
            foreach (LilyFrameSite site in Sites)
            {
                try
                {
                    Page.Allow(site.Origin, site.Functions, site.Values);
                }
                catch (EmbedException e)
                {
                    Debug.LogError($"LilyFrame: the site {site.Origin} is not bound: {e.Message}", this);
                }
            }
            if (string.IsNullOrEmpty(File))
            {
                return;
            }
            try
            {
                Show(File);
            }
            catch (EmbedException e)
            {
                Debug.LogError($"LilyFrame: the page cannot be shown: {e.Message}", this);
            }
        }

        private void Close()
        {
            if (Page == null)
            {
                return;
            }
#if UNITY_EDITOR
            UnityEditor.AssemblyReloadEvents.beforeAssemblyReload -= Close;
#endif
            Page page = Page;
            try
            {
                page.Dispose();
            }
            catch (EmbedException e) when (e.Status == Status.Busy && SynchronizationContext.Current != null)
            {
                // (DestroyImmediate, in a function that the page is calling: the page ends once that is over.)
                SynchronizationContext.Current.Post(_ => page.Dispose(), null);
            }
            Page = null;
            Destroy(Texture);
            Texture = null;
        }

        private void LateUpdate()
        {
            if (Page == null)
            {
                return;
            }
            if (_size != (Width, Height, Scale))
            {
                _size = (Width, Height, Scale);
                Page.Resize(Width, Height, Scale);
            }
            try
            {
                if (!Page.Threaded)
                {
                    Page.Update(out _);
                }
                // (What the page has just told may have ended it.)
                if (Page != null)
                {
                    Draw();
                }
            }
            catch (EmbedException e) when (e.Status is Status.Unsupported or Status.WrongThread)
            {
                // Each frame would fail as this one did.
                Debug.LogException(e, this);
                End();
            }
            catch (EmbedException e) when (e.Status == Status.Panic)
            {
                // The page has ended, and the last of its events, taken below, says why.
            }
            for (int i = 0; i < MAX_EVENTS && Page != null && Page.Poll(out PageEvent said); i++)
            {
                Hear(said);
            }
        }

        /// <summary>Writes what changed of the page straight into the texture's memory.</summary>
        private unsafe void Draw()
        {
            while (true)
            {
                var pixels = (IntPtr)Texture.GetRawTextureData<byte>().GetUnsafePtr();
                switch (Page.CopyPixels(pixels, Texture.width, Texture.height, 0, ref _picture))
                {
                    case Status.Ok:
                        Texture.Apply(false, false);
                        return;
                    case Status.BufferTooSmall:
                        Texture.Reinitialize(_picture.Width, _picture.Height);
                        break;
                    default:
                        return;
                }
            }
        }

        private void Changed(string name, string json)
        {
            foreach (LilyFrameValue value in Values)
            {
                if (value.Name == name)
                {
                    value.Tell(json);
                }
            }
        }

        private void Hear(PageEvent said)
        {
            // (The page reports its own mistakes while it is watched.)
            bool reported = Watch && Application.isEditor;
            switch (said.Kind)
            {
                case EventKind.Address:
                    AddressChanged.Invoke(said.Text);
                    break;
                case EventKind.LoadFailed when !reported:
                    Debug.LogError($"LilyFrame: the page cannot be shown: {Line(said.Text)}", this);
                    break;
                case EventKind.Dead:
                    Debug.LogError($"LilyFrame: the page has ended: {Line(said.Text)}", this);
                    break;
                case EventKind.Console when said.Value == 0:
                    Debug.Log($"LilyFrame: {Line(said.Text)}", this);
                    break;
                case EventKind.Console when said.Value == 1:
                    Debug.LogWarning($"LilyFrame: {Line(said.Text)}", this);
                    break;
                case EventKind.Console when !reported:
                    Debug.LogError($"LilyFrame: {Line(said.Text)}", this);
                    break;
                case EventKind.Clipboard:
                    GUIUtility.systemCopyBuffer = said.Text;
                    break;
            }
            Said?.Invoke(said);
            if (said.Kind == EventKind.Dead)
            {
                End();
            }
        }

        /// <summary>The page cannot go on: there is none any more.</summary>
        private void End()
        {
            bool web = Address != "";
            Close();
            if (web)
            {
                AddressChanged.Invoke("");
            }
        }

        private static string Line(string text) => text.Length > MAX_LINE ? text.Substring(0, MAX_LINE) : text;
    }
}
