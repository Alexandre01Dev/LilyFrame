#pragma once

#include "CoreMinimal.h"
#include "LilyFrameView.h"

DECLARE_LOG_CATEGORY_EXTERN(LogLilyFrame, Log, All);

namespace LilyFrame
{
	inline std::string ToUtf8(const FString& Text)
	{
		const FTCHARToUTF8 Utf8(*Text, Text.Len());
		return std::string(reinterpret_cast<const char*>(Utf8.Get()), Utf8.Length());
	}

	inline FString FromUtf8(const std::string& Text)
	{
		const FUTF8ToTCHAR Units(Text.data(), static_cast<int32>(Text.size()));
		return FString(Units.Length(), Units.Get());
	}

	/** Writes a call's error, if it has one, in the log. Whether the call went well. */
	inline bool Report(const FLilyFrameError& Error)
	{
		if (Error)
		{
			UE_LOG(LogLilyFrame, Warning, TEXT("%s"), *FromUtf8(Error.Text));
		}
		return !Error;
	}
}
