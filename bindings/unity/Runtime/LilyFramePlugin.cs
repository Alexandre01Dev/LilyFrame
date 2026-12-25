using System;
using System.IO;
using LilyFrame.Embed;
using UnityEngine;

namespace LilyFrame
{
    /// <summary>The native library, opened once from where Unity puts a package's plugins.</summary>
    internal static class LilyFramePlugin
    {
#if UNITY_EDITOR_WIN
        private const string FILE = "Windows/lilyframe_embed.dll";
#elif UNITY_EDITOR_OSX
        private const string FILE = "macOS/liblilyframe_embed.dylib";
#elif UNITY_EDITOR_LINUX
        private const string FILE = "Linux/liblilyframe_embed.so";
#elif UNITY_STANDALONE_WIN
        private const string FILE = "Plugins/x86_64/lilyframe_embed.dll";
#elif UNITY_STANDALONE_OSX
        private const string FILE = "PlugIns/liblilyframe_embed.dylib";
#else
        private const string FILE = "Plugins/liblilyframe_embed.so";
#endif

#if UNITY_EDITOR
        private const string CHOSEN = "LilyFrame.Frog";

        /// <summary>Froglet's compiler: $LILYFRAME_FROG, else the one chosen, else the PATH's.</summary>
        private static string Frog
        {
            get
            {
                string chosen = UnityEditor.EditorPrefs.GetString(CHOSEN, "");
                bool told = !string.IsNullOrEmpty(Environment.GetEnvironmentVariable("LILYFRAME_FROG"));
                return told || chosen == "" ? null : chosen;
            }
        }

        // (An editor that the Hub starts does not have the terminal's PATH.)
        [UnityEditor.MenuItem("Tools/LilyFrame/Choose Froglet's Compiler...")]
        private static void ChooseFrog()
        {
            string file = UnityEditor.EditorUtility.OpenFilePanel("Where is frog?", "", "");
            if (file != "")
            {
                UnityEditor.EditorPrefs.SetString(CHOSEN, file);
            }
        }
#else
        /// <summary>None: a player holds pages that are built.</summary>
        private const string Frog = "";
#endif

        /// <summary>Where a player has the program that shows pages of the web, in its StreamingAssets.</summary>
        internal const string SHIPPED_WEB = "LilyFrame/web";

        /// <summary>The same in the package, whose name Unity's importer passes over: its libraries are not the game's.
        /// macOS alone has one so far.</summary>
        internal const string WEB = "Packages/com.lilyframe.embed/Runtime/Plugins/macOS/web~";

        private static bool _open;

        /// <summary>
        /// An application that keeps the library elsewhere calls <see cref="Library.Open"/> before its first page, or
        /// sets $LILYFRAME_EMBED. When the file is not here either, <see cref="Library"/> leaves its name to Unity.
        /// </summary>
        public static void Open()
        {
            if (_open)
            {
                return;
            }
#if UNITY_EDITOR
            string file = Path.GetFullPath("Packages/com.lilyframe.embed/Runtime/Plugins/" + FILE);
            string web = Path.GetFullPath(WEB);
#else
            string file = Path.Combine(Application.dataPath, FILE);
            string web = Path.Combine(Application.streamingAssetsPath, SHIPPED_WEB);
#endif
            bool told = !string.IsNullOrEmpty(Environment.GetEnvironmentVariable("LILYFRAME_EMBED"));
            try
            {
                // (A library kept elsewhere has its folder web beside it.)
                Library.Open(told ? null : file, dataFolder: Path.Combine(Application.persistentDataPath, "LilyFrame"),
                    frog: Frog, pageHost: told ? null : web);
            }
            catch (EmbedException e) when (e.Status == Status.AlreadySet)
            {
                // The application opened it, or it stayed open while Unity reloaded its scripts.
            }
            _open = true;
        }
    }
}
