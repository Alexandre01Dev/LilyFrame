using System;
using System.IO;
using LilyFrame.Embed;
using UnityEngine;

namespace LilyFrame
{
    /// <summary>Where a project keeps its pages and its scripts.</summary>
    public static class LilyFrameFiles
    {
        /// <summary>
        /// A Froglet script without a page (.flet), for rules, tools and mods, started. In the editor, it is loaded
        /// again when its file is saved. Dispose it.
        /// </summary>
        /// <param name="file">Found as <see cref="LilyFramePage.File"/> is.</param>
        /// <exception cref="EmbedException">Why it is not there: for a mistake in it, the file, the line and the
        /// column.</exception>
        public static Script OpenScript(string file)
        {
            LilyFramePlugin.Open();
            return Script.Open(PathOf(file),
                new ViewOptions { Width = 1, Height = 1, Watch = Application.isEditor });
        }

        /// <summary>The whole path of a page: under StreamingAssets, or, in the editor, from "Assets/". An address of
        /// the web is itself.</summary>
        public static string PathOf(string file)
        {
            if (Page.IsAddress(file))
            {
                return file;
            }
            const string SHIPPED = "Assets/StreamingAssets/";
            if (file.StartsWith(SHIPPED, StringComparison.Ordinal))
            {
                file = file.Substring(SHIPPED.Length);
            }
#if UNITY_EDITOR
            else if (file.StartsWith("Assets/", StringComparison.Ordinal)
                || file.StartsWith("Packages/", StringComparison.Ordinal))
            {
                return Path.GetFullPath(file);
            }
#endif
            return Path.GetFullPath(Path.Combine(Application.streamingAssetsPath, file));
        }

        /// <summary>For a component's Reset, when it is added in the editor: the path of a file beside its script.
        /// </summary>
        public static string Beside(MonoBehaviour script, string file)
        {
#if UNITY_EDITOR
            string path = UnityEditor.AssetDatabase.GetAssetPath(UnityEditor.MonoScript.FromMonoBehaviour(script));
            return path.Substring(0, path.LastIndexOf('/') + 1) + file;
#else
            return file;
#endif
        }
    }
}
