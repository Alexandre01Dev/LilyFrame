using System.IO;
using UnrealBuildTool;

public class LilyFrame : ModuleRules
{
	public LilyFrame(ReadOnlyTargetRules Target) : base(Target)
	{
		PCHUsage = PCHUsageMode.UseExplicitOrSharedPCHs;

		PublicDependencyModuleNames.AddRange(new string[] { "Core", "CoreUObject", "Engine", "InputCore", "Json", "Slate", "SlateCore", "UMG" });
		PrivateDependencyModuleNames.AddRange(new string[] { "ApplicationCore", "Projects", "RHI" });

		// pack.sh puts the header in the plugin; a plugin built from LilyFrame's own repository finds it there.
		string Header = Path.Combine(PluginDirectory, "Source", "ThirdParty", "LilyFrame", "include");
		if (!Directory.Exists(Header))
		{
			Header = Path.GetFullPath(Path.Combine(PluginDirectory, "..", "..", "native", "lilyframe-embed", "include"));
		}
		PublicSystemIncludePaths.Add(Header);

		// Loaded by their path when the first page is made: nothing to link, but a packaged game must carry them. lilyframe_embed
		// is the page, lilyframe_jsbridge its JavaScript, fletvm_dom the Froglet of a page that was not built with --release, and the
		// folder web, where there is one, the program that shows pages of the web.
		string Libraries = Path.Combine(PluginDirectory, "Binaries", "ThirdParty", "LilyFrame", Target.Platform.ToString());
		if (Directory.Exists(Libraries))
		{
			foreach (string Library in Directory.GetFiles(Libraries, "*", SearchOption.AllDirectories))
			{
				RuntimeDependencies.Add(Library);
			}
		}
	}
}
