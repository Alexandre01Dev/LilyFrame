#pragma once

#include "CoreMinimal.h"

struct FLilyFrameLibrary;

namespace LilyFrame
{
	/** Where the native library is, for an application that keeps it in a place of its own. Before the first page. */
	LILYFRAME_API void SetLibraryFile(const FString& File);

	/**
	 * Froglet's compiler, which builds the pages of the game's own as they change: in the editor alone. Before the first page.
	 * Without it, the one of $LILYFRAME_FROG, else the frog on the PATH. (An editor started from the Finder has no shell's PATH.)
	 */
	LILYFRAME_API void SetFrogFile(const FString& File);

	/** The folder of the program that shows pages of the web. Before the first page. Without it, `web` beside the native library. */
	LILYFRAME_API void SetPageHostFolder(const FString& Folder);

	/**
	 * The native library, loaded the first time it is asked for: from SetLibraryFile's path, $LILYFRAME_EMBED, the plugin's
	 * Binaries/ThirdParty/LilyFrame, or ../lib beside the plugin. Null when none has it, and OutError tells what was tried.
	 */
	LILYFRAME_API const FLilyFrameLibrary* GetLibrary(FString& OutError);
}
