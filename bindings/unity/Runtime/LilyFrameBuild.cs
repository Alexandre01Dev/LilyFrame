#if UNITY_EDITOR
using System.IO;
using UnityEditor;
using UnityEditor.Build;

namespace LilyFrame
{
    /// <summary>Puts in a player for macOS the program that shows pages of the web, which is no asset and which Unity
    /// would leave out. Without the folder in the package, the player has none.</summary>
    internal sealed class LilyFrameBuild : BuildPlayerProcessor
    {
        public override int callbackOrder => 0;

        public override void PrepareForBuild(BuildPlayerContext context)
        {
            string web = Path.GetFullPath(LilyFramePlugin.WEB);
            if (context.BuildPlayerOptions.target == BuildTarget.StandaloneOSX && Directory.Exists(web))
            {
                context.AddAdditionalPathToStreamingAssets(web, LilyFramePlugin.SHIPPED_WEB);
            }
        }
    }
}
#endif
