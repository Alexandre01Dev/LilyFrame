// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "CoreMinimal.h"

#include <filesystem>
#include <string>

namespace Stub
{
	// (A path of the standard library's converts both ways, whatever the text is.)
	inline std::u16string Utf16(const std::string& Text) { return std::filesystem::path(Text).u16string(); }
	inline std::string Utf8(const std::u16string& Text) { return std::filesystem::path(Text).string(); }
}

// Neither ends with a NUL when it is made with a length: what follows here is to be seen where a reader counts on one.
class FTCHARToUTF8
{
public:
	FTCHARToUTF8(const TCHAR* Text, int32 Length) : Bytes(Stub::Utf8({ Text, static_cast<size_t>(Length) }) + "JUNK") {}
	const ANSICHAR* Get() const { return Bytes.data(); }
	int32 Length() const { return static_cast<int32>(Bytes.size()) - 4; }

private:
	const std::string Bytes;
};

class FUTF8ToTCHAR
{
public:
	FUTF8ToTCHAR(const ANSICHAR* Text, int32 Length) : Units(Stub::Utf16({ Text, static_cast<size_t>(Length) }) + u"JUNK") {}
	const TCHAR* Get() const { return Units.data(); }
	int32 Length() const { return static_cast<int32>(Units.size()) - 4; }

private:
	const std::u16string Units;
};

#define ANSI_TO_TCHAR(Text) Stub::Utf16(Text).c_str()

class FString
{
public:
	FString() = default;
	FString(const TCHAR* Text) : Units(Text) {}
	FString(int32 Length, const TCHAR* Text) : Units(Text, Length) {}

	const TCHAR* operator*() const { return Units.c_str(); }
	int32 Len() const { return static_cast<int32>(Units.size()); }
	bool IsEmpty() const { return Units.empty(); }
	void Empty() { Units.clear(); }

	FString Left(int32 Count) const { return Mid(0, Count); }
	FString Mid(int32 Start) const { return Mid(Start, Len()); }
	FString Mid(int32 Start, int32 Count) const
	{
		const int32 From = std::clamp(Start, 0, Len());
		return FString(std::clamp(Count, 0, Len() - From), **this + From);
	}

	bool Split(const FString& Between, FString* OutLeft, FString* OutRight) const
	{
		const size_t At = Units.find(Between.Units);
		if (At == Units.npos)
		{
			return false;
		}
		*OutLeft = Left(static_cast<int32>(At));
		*OutRight = Mid(static_cast<int32>(At) + Between.Len());
		return true;
	}

	FString& operator+=(const FString& Other)
	{
		Units += Other.Units;
		return *this;
	}
	friend FString operator+(FString A, const FString& B) { return A += B; }

	/** (Whatever the case of its letters, as Unreal's.) */
	friend bool operator==(const FString& A, const FString& B)
	{
		const auto IsSame = [](TCHAR X, TCHAR Y) { return Lower(X) == Lower(Y); };
		return std::equal(A.Units.begin(), A.Units.end(), B.Units.begin(), B.Units.end(), IsSame);
	}

	/** With %s, %d and %%. */
	template <class... T>
	static FString Printf(const TCHAR* Format, T... Values)
	{
		static_assert(((std::is_same_v<T, int32> || std::is_convertible_v<T, const TCHAR*>) && ...), "%s is for a TCHAR*, %d for an int32");
		const std::vector<FString> Texts = { TextOf(Values)... };
		size_t Used = 0;
		FString Out;
		for (const TCHAR* At = Format; *At; ++At)
		{
			if (*At != u'%' || *++At == u'%')
			{
				Out.Units += *At;
				continue;
			}
			check((*At == u's' || *At == u'd') && Used < Texts.size());
			Out += Texts[Used++];
		}
		check(Used == Texts.size());
		return Out;
	}

private:
	static TCHAR Lower(TCHAR Unit) { return Unit >= u'A' && Unit <= u'Z' ? Unit + 32 : Unit; }
	static FString TextOf(const TCHAR* Text) { return Text; }
	static FString TextOf(int32 Number) { return ANSI_TO_TCHAR(std::to_string(Number)); }

	std::u16string Units;
};

struct FName
{
	FName(const TCHAR*) {}
};

struct FText
{
	static FText FromString(const FString&) { return {}; }
};
#define LOCTEXT(Key, Text) FText::FromString(TEXT(Text))
