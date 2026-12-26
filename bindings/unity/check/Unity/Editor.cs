// Stand-ins for Unity, written for this check: enough to run the package's components, no proof that Unity does the same.
// What is internal is the check's own, not Unity's.
using System;
using System.Collections.Generic;

namespace UnityEditor
{
    public static class AssemblyReloadEvents
    {
        public delegate void AssemblyReloadCallback();

        public static event AssemblyReloadCallback beforeAssemblyReload;

        internal static void Reload() => beforeAssemblyReload?.Invoke();
    }

    public sealed class MonoScript : UnityEngine.Object
    {
        public static MonoScript FromMonoBehaviour(UnityEngine.MonoBehaviour behaviour) =>
            new MonoScript { name = behaviour.GetType().Name };
    }

    public static class AssetDatabase
    {
        /// <summary>As if the sample of that name was imported, by check.sh.</summary>
        public static string GetAssetPath(UnityEngine.Object assetObject) =>
            $"Assets/Samples/{assetObject.name}/{assetObject.name}.cs";
    }

    /// <summary>Nothing was chosen.</summary>
    public static class EditorPrefs
    {
        public static string GetString(string key, string defaultValue) => defaultValue;

        public static void SetString(string key, string value)
        {
        }
    }

    public static class EditorUtility
    {
        public static string OpenFilePanel(string title, string directory, string extension) => "";
    }

    public sealed class MenuItem : Attribute
    {
        public MenuItem(string itemName)
        {
        }
    }

    public enum BuildTarget { StandaloneOSX = 2, StandaloneWindows64 = 19 }

    public struct BuildPlayerOptions
    {
        public BuildTarget target { get; set; }
    }
}

namespace UnityEditor.Build
{
    public sealed class BuildPlayerContext
    {
        internal readonly List<(string From, string To)> Added = new List<(string, string)>();

        public BuildPlayerOptions BuildPlayerOptions { get; internal set; }

        public void AddAdditionalPathToStreamingAssets(string directoryOrFile, string pathInStreamingAssets = null) =>
            Added.Add((directoryOrFile, pathInStreamingAssets));
    }

    public abstract class BuildPlayerProcessor
    {
        public virtual int callbackOrder => 0;

        public abstract void PrepareForBuild(BuildPlayerContext buildPlayerContext);
    }
}
