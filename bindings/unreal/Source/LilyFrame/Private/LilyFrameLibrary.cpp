#include "LilyFrameLibrary.h"

#include "HAL/PlatformMisc.h"
#include "HAL/PlatformProcess.h"
#include "Interfaces/IPluginManager.h"
#include "LilyFrameInternal.h"
#include "Misc/Paths.h"
#include "Modules/ModuleManager.h"

DEFINE_LOG_CATEGORY(LogLilyFrame);

/** The library once it is loaded. Never unloaded: it keeps threads of its own, and the render thread gives it pictures back late. */
static const FLilyFrameLibrary* Loaded;

class FLilyFrameModule : public IModuleInterface
{
	virtual void ShutdownModule() override
	{
		// (The last pages end on other threads.)
		if (Loaded && !Loaded->Finish(std::chrono::seconds(5)))
		{
			UE_LOG(LogLilyFrame, Warning, TEXT("A page has not ended after 5 seconds"));
		}
	}
};

IMPLEMENT_MODULE(FLilyFrameModule, LilyFrame)

#if PLATFORM_WINDOWS
static const TCHAR* const LibraryName = TEXT("lilyframe_embed.dll");
#elif PLATFORM_MAC
static const TCHAR* const LibraryName = TEXT("liblilyframe_embed.dylib");
#else
static const TCHAR* const LibraryName = TEXT("liblilyframe_embed.so");
#endif

static FString GivenFile;
static FString GivenFrog;
static FString GivenPageHost;

void LilyFrame::SetLibraryFile(const FString& File)
{
	GivenFile = File;
}

void LilyFrame::SetFrogFile(const FString& File)
{
	GivenFrog = File;
}

void LilyFrame::SetPageHostFolder(const FString& Folder)
{
	GivenPageHost = Folder;
}

const FLilyFrameLibrary* LilyFrame::GetLibrary(FString& OutError)
{
	check(IsInGameThread());
	if (Loaded)
	{
		return Loaded;
	}

	TArray<FString> Files;
	if (!GivenFile.IsEmpty())
	{
		Files.Add(GivenFile);
	}
	const FString NamedFile = FPlatformMisc::GetEnvironmentVariable(TEXT("LILYFRAME_EMBED"));
	if (!NamedFile.IsEmpty())
	{
		Files.Add(NamedFile);
	}
	if (const TSharedPtr<IPlugin> Plugin = IPluginManager::Get().FindPlugin(TEXT("LilyFrame")))
	{
		const FString Folder = Plugin->GetBaseDir();
		Files.Add(FPaths::Combine(Folder, TEXT("Binaries/ThirdParty/LilyFrame"), FPlatformProcess::GetBinariesSubdirectory(), LibraryName));
		Files.Add(FPaths::Combine(Folder, TEXT("../lib"), LibraryName));
	}

	OutError = TEXT("LilyFrame's native library cannot be used. Tried, in this order:");
	for (const FString& Place : Files)
	{
		const FString File = FPaths::ConvertRelativePathToFull(Place);
		if (!FPaths::FileExists(File))
		{
			OutError += FString::Printf(TEXT("\n  %s: there is no such file"), *File);
			continue;
		}
		void* const Handle = FPlatformProcess::GetDllHandle(*File);
		if (!Handle)
		{
			OutError += FString::Printf(TEXT("\n  %s: the system does not load it"), *File);
			continue;
		}
		FLilyFrameLibrary* const Library = new FLilyFrameLibrary;
		const std::string Why = Library->Bind([Handle](const char* Name) { return FPlatformProcess::GetDllExport(Handle, ANSI_TO_TCHAR(Name)); });
		if (!Why.empty())
		{
			OutError += FString::Printf(TEXT("\n  %s: %s"), *File, *FromUtf8(Why));
			FPlatformProcess::FreeDllHandle(Handle);
			delete Library;
			continue;
		}

		const std::string Saved = ToUtf8(FPaths::ConvertRelativePathToFull(FPaths::Combine(FPaths::ProjectSavedDir(), TEXT("LilyFrame"))));
		lfe_library_options Options = {};
		Options.size = sizeof(Options);
		Options.data_folder = Saved.c_str();
		const std::string PageHost = GivenPageHost.IsEmpty() ? std::string() : ToUtf8(FPaths::ConvertRelativePathToFull(GivenPageHost));
		Options.page_host = PageHost.empty() ? nullptr : PageHost.c_str();
#if WITH_EDITOR
		const std::string Frog = ToUtf8(GivenFrog);
		Options.frog = Frog.empty() ? nullptr : Frog.c_str();
#else
		// (A packaged game never runs a compiler: its pages are built.)
		Options.frog = "";
#endif
		Report(Library->Say(Library->init(LFE_ABI_VERSION, &Options)));
		UE_LOG(LogLilyFrame, Log, TEXT("The native library is %s"), *File);
		Loaded = Library;
		OutError.Empty();
		return Loaded;
	}
	return nullptr;
}
