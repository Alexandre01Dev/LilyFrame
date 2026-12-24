#pragma once

// What the keys Slate tells become for a page, with nothing of Unreal's: check/check.cpp runs it alone.

#include "LilyFrameView.h"

/** The systems whose code for a key tells its place on the keyboard: a scan code on Windows, a virtual key code on a Mac. */
enum class ELilyFrameKeyCodes
{
	None,
	Windows,
	Mac
};

/**
 * The number of a key for FLilyFrameView::Key, 0 when it has none. A page knows a key by its place, Slate by what the user's
 * keyboard writes on it: where the system's code tells the place it decides, elsewhere Slate's name for the key does.
 */
inline uint32_t LilyFrameKey(const FLilyFrameLibrary& Library, std::string_view SlateName, uint32_t Code, ELilyFrameKeyCodes Codes)
{
	// The characters of a US keyboard in the order of their codes; a space where the code is another key's.
	constexpr std::string_view Windows = "  1234567890-=  QWERTYUIOP[]  ASDFGHJKL;'` \\ZXCVBNM,./";
	constexpr std::string_view Mac = "ASDFHGZXCV BQWERYT123465=97-80]OU[IP LJ'K;\\,/NM.  `";
	const std::string_view Places = Codes == ELilyFrameKeyCodes::Windows ? Windows : Codes == ELilyFrameKeyCodes::Mac ? Mac : std::string_view();
	// (0 is A's code on a Mac, but also the code of a key pressed by a program, a UWidgetInteractionComponent for one.)
	if (Code != 0 && Code < Places.size() && Places[Code] != ' ')
	{
		return Library.key_from_name(std::string(1, Places[Code]).c_str());
	}

	// Slate calls Command Control on a Mac, and the other way round; the codes do not.
	static constexpr std::pair<uint32_t, const char*> MacCodes[] = {
		{ 0x0A, "IntlBackslash" }, { 0x36, "MetaRight" }, { 0x37, "MetaLeft" }, { 0x3B, "ControlLeft" }, { 0x3E, "ControlRight" },
		{ 0x4C, "NumpadEnter" }
	};
	for (const auto& [MacCode, Web] : MacCodes)
	{
		if (Codes == ELilyFrameKeyCodes::Mac && Code == MacCode)
		{
			return Library.key_from_name(Web);
		}
	}
	if (Codes == ELilyFrameKeyCodes::Windows && Code == 0x56)
	{
		return Library.key_from_name("IntlBackslash");
	}

	// Slate's names that are not the web's. (Its Quote writes ", and has no place of its own; its Apostrophe is the web's Quote.)
	static constexpr std::pair<std::string_view, const char*> Names[] = {
		{ "BackSpace", "Backspace" }, { "SpaceBar", "Space" }, { "Quote", "" }, { "Apostrophe", "Quote" }, { "Equals", "Equal" },
		{ "Hyphen", "Minus" }, { "Tilde", "Backquote" }, { "LeftBracket", "BracketLeft" }, { "RightBracket", "BracketRight" },
		{ "Zero", "0" }, { "One", "1" }, { "Two", "2" }, { "Three", "3" }, { "Four", "4" },
		{ "Five", "5" }, { "Six", "6" }, { "Seven", "7" }, { "Eight", "8" }, { "Nine", "9" },
		{ "NumPadZero", "Numpad0" }, { "NumPadOne", "Numpad1" }, { "NumPadTwo", "Numpad2" }, { "NumPadThree", "Numpad3" },
		{ "NumPadFour", "Numpad4" }, { "NumPadFive", "Numpad5" }, { "NumPadSix", "Numpad6" }, { "NumPadSeven", "Numpad7" },
		{ "NumPadEight", "Numpad8" }, { "NumPadNine", "Numpad9" }, { "Multiply", "NumpadMultiply" }, { "Add", "NumpadAdd" },
		{ "Subtract", "NumpadSubtract" }, { "Decimal", "NumpadDecimal" }, { "Divide", "NumpadDivide" },
		{ "LeftShift", "ShiftLeft" }, { "RightShift", "ShiftRight" }, { "LeftControl", "ControlLeft" }, { "RightControl", "ControlRight" },
		{ "LeftAlt", "AltLeft" }, { "RightAlt", "AltRight" }, { "LeftCommand", "MetaLeft" }, { "RightCommand", "MetaRight" }
	};
	for (const auto& [Slate, Web] : Names)
	{
		if (Slate == SlateName)
		{
			return Library.key_from_name(Web);
		}
	}
	return Library.key_from_name(std::string(SlateName).c_str());
}

/**
 * Slate tells a key and the text it types apart, the text right after the key. A page wants them together: the text is what its
 * script sees as the key, on the user's own keyboard. So a key that may type waits here for its text, which comes before any
 * other key; without one (a dead key), it is given alone at the next.
 */
class FLilyFrameKeyboard
{
public:
	/** Character: what the key has on the user's keyboard without modifiers, 0 for none (FKeyEvent::GetCharacter). */
	FLilyFrameError Down(FLilyFrameView& View, uint32_t Key, uint32_t Mods, bool bRepeat, uint32_t Character)
	{
		FLilyFrameError Error = Flush(View);
		const uint32_t Action = bRepeat ? LFE_KEY_REPEAT : LFE_KEY_DOWN;
		// (Windows sets the highest bit for a dead key. Its AltGr is Control and Alt, and types.)
		Character &= 0x7FFFFFFF;
		const bool bAltGr = (Mods & LFE_MOD_CONTROL) && (Mods & LFE_MOD_ALT);
		bShortcut = (Mods & LFE_MOD_SUPER) || ((Mods & LFE_MOD_CONTROL) && !bAltGr);
		if (!bShortcut && Types(Character))
		{
			Waiting = { Action, Key, Mods };
			bWaiting = true;
			return Error;
		}
		const bool bUpper = Character >= 'A' && Character <= 'Z';
		const char Letter[2] = { static_cast<char>(bUpper ? Character + 0x20 : Character), 0 };
		FLilyFrameError Own = View.Key(Action, Key, Mods, bShortcut && Character > ' ' && Character < 0x7F ? Letter : nullptr);
		return Error ? Error : Own;
	}

	/** One UTF-16 unit of what was typed (FCharacterEvent::GetCharacter). */
	FLilyFrameError Typed(FLilyFrameView& View, uint32_t Unit)
	{
		if (Unit >= 0xD800 && Unit < 0xDC00)
		{
			High = Unit;
			return {};
		}
		const uint32_t First = std::exchange(High, 0);
		if (Unit >= 0xDC00 && Unit < 0xE000)
		{
			Unit = First ? 0x10000 + ((First - 0xD800) << 10) + (Unit - 0xDC00) : 0;
		}
		// Enter, Backspace and Escape were told as keys, a shortcut's letter as well.
		if (bShortcut || !Types(Unit))
		{
			return {};
		}
		const std::string Text = Utf8(Unit);
		return std::exchange(bWaiting, false) ? View.Key(Waiting.Action, Waiting.Key, Waiting.Mods, Text.c_str()) : View.Text(Text);
	}

	FLilyFrameError Up(FLilyFrameView& View, uint32_t Key, uint32_t Mods)
	{
		FLilyFrameError Error = Flush(View);
		bShortcut = false;
		FLilyFrameError Own = View.Key(LFE_KEY_UP, Key, Mods, nullptr);
		return Error ? Error : Own;
	}

	/** Gives the key that waits without its text: before another key, and when the keyboard goes elsewhere. */
	FLilyFrameError Flush(FLilyFrameView& View)
	{
		return std::exchange(bWaiting, false) ? View.Key(Waiting.Action, Waiting.Key, Waiting.Mods, nullptr) : FLilyFrameError();
	}

private:
	/** Not a control character, nor one of the codes a Mac gives its arrows and function keys. */
	static bool Types(uint32_t Character)
	{
		return Character >= 0x20 && !(Character >= 0x7F && Character < 0xA0) && !(Character >= 0xF700 && Character < 0xF900);
	}

	static std::string Utf8(uint32_t Character)
	{
		const auto Tail = [Character](int Shift) { return static_cast<char>(0x80 | ((Character >> Shift) & 0x3F)); };
		if (Character < 0x80)
		{
			return { static_cast<char>(Character) };
		}
		if (Character < 0x800)
		{
			return { static_cast<char>(0xC0 | (Character >> 6)), Tail(0) };
		}
		if (Character < 0x10000)
		{
			return { static_cast<char>(0xE0 | (Character >> 12)), Tail(6), Tail(0) };
		}
		return { static_cast<char>(0xF0 | (Character >> 18)), Tail(12), Tail(6), Tail(0) };
	}

	struct FStroke
	{
		uint32_t Action, Key, Mods;
	};
	FStroke Waiting = {};
	bool bWaiting = false;
	bool bShortcut = false;
	uint32_t High = 0;
};
