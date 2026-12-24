// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include "Dom/JsonObject.h"
#include "Serialization/JsonReader.h"
#include "Serialization/JsonWriter.h"

#include <string>
#include <string_view>

namespace Stub
{
	/** Writes JSON without a space, in UTF-16. */
	class FJsonPrinter
	{
	public:
		void Put(const FJsonValue& Value) { std::visit(*this, Value.StubHeld); }

		void operator()(std::monostate) { Out += u"null"; }
		void operator()(bool bValue) { Out += bValue ? u"true" : u"false"; }
		void operator()(double Number)
		{
			char Digits[40];
			std::snprintf(Digits, sizeof(Digits), "%.17g", Number);
			Out += Utf16(Digits);
		}
		void operator()(const FString& Text)
		{
			Out += u'"';
			for (const TCHAR Unit : std::u16string_view(*Text, Text.Len()))
			{
				char Code[8];
				std::snprintf(Code, sizeof(Code), "\\u%04x", static_cast<unsigned>(Unit));
				Out += Unit < u' ' || Unit == u'"' || Unit == u'\\' ? Utf16(Code) : std::u16string(1, Unit);
			}
			Out += u'"';
		}
		void operator()(const FJsonValue::FArray& Values)
		{
			TCHAR Before = u'[';
			for (const TSharedPtr<FJsonValue>& Value : Values)
			{
				Out += std::exchange(Before, u',');
				Put(*Value);
			}
			Out += Before == u'[' ? u"[]" : u"]";
		}
		void operator()(const TSharedPtr<FJsonObject>& Object)
		{
			TCHAR Before = u'{';
			for (const auto& Field : Object->StubFields)
			{
				Out += std::exchange(Before, u',');
				(*this)(Field.Key);
				Out += u':';
				Put(*Field.Value);
			}
			Out += Before == u'{' ? u"{}" : u"}";
		}

		std::u16string Out;
	};

	/** Reads JSON: null where it is none. */
	class FJsonParser
	{
	public:
		explicit FJsonParser(const FString& Json) : Rest(*Json, Json.Len()) {}

		TSharedPtr<FJsonValue> Whole()
		{
			const TSharedPtr<FJsonValue> Value = Next();
			return Peek() == 0 ? Value : nullptr;
		}

	private:
		TCHAR Peek()
		{
			Rest.remove_prefix(std::min(Rest.find_first_not_of(u" \t\r\n"), Rest.size()));
			return Rest.empty() ? 0 : Rest.front();
		}
		bool Take(TCHAR Unit)
		{
			const bool bThere = Peek() == Unit;
			Rest.remove_prefix(bThere ? 1 : 0);
			return bThere;
		}

		TSharedPtr<FJsonValue> Next()
		{
			switch (Peek())
			{
			case u'"':
			{
				FString Text;
				return ReadText(Text) ? TSharedPtr<FJsonValue>(MakeShared<FJsonValueString>(Text)) : nullptr;
			}
			case u'[':
			{
				FJsonValue::FArray Values;
				const bool bRead = ReadItems(u'[', u']', [&] {
					Values.Add(Next());
					return Values[Values.Num() - 1].IsValid();
				});
				return bRead ? TSharedPtr<FJsonValue>(MakeShared<FJsonValueArray>(Values)) : nullptr;
			}
			case u'{':
			{
				const TSharedRef<FJsonObject> Object = MakeShared<FJsonObject>();
				const bool bRead = ReadItems(u'{', u'}', [&] {
					FString Name;
					const TSharedPtr<FJsonValue> Value = ReadText(Name) && Take(u':') ? Next() : nullptr;
					Object->SetField(Name, Value);
					return Value.IsValid();
				});
				return bRead ? TSharedPtr<FJsonValue>(MakeShared<FJsonValueObject>(Object)) : nullptr;
			}
			default:
				return ReadWord();
			}
		}

		/** What is between two brackets, with commas between. */
		template <class FReadItem>
		bool ReadItems(TCHAR Open, TCHAR Close, FReadItem ReadItem)
		{
			Take(Open);
			if (Take(Close))
			{
				return true;
			}
			do
			{
				if (!ReadItem())
				{
					return false;
				}
			}
			while (Take(u','));
			return Take(Close);
		}

		bool ReadText(FString& Out)
		{
			std::u16string Text;
			for (bool bIn = Take(u'"'); bIn && !Rest.empty();)
			{
				TCHAR Unit = Rest.front();
				Rest.remove_prefix(1);
				if (Unit == u'"')
				{
					Out = FString(static_cast<int32>(Text.size()), Text.data());
					return true;
				}
				if (Unit == u'\\' && !Rest.empty())
				{
					constexpr std::u16string_view Names = u"bfnrt", Meant = u"\b\f\n\r\t";
					Unit = Rest.front();
					Rest.remove_prefix(1);
					if (const size_t Named = Names.find(Unit); Named != Names.npos)
					{
						Unit = Meant[Named];
					}
					else if (Unit == u'u' && Rest.size() >= 4)
					{
						Unit = static_cast<TCHAR>(std::strtoul(Utf8(std::u16string(Rest.substr(0, 4))).c_str(), nullptr, 16));
						Rest.remove_prefix(4);
					}
				}
				Text += Unit;
			}
			return false;
		}

		/** null, true, false or a number. */
		TSharedPtr<FJsonValue> ReadWord()
		{
			const std::u16string Units(Rest.substr(0, Rest.find_first_of(u",]} \t\r\n")));
			const std::string Word = Utf8(Units);
			Rest.remove_prefix(Units.size());
			if (Word == "null")
			{
				return MakeShared<FJsonValueNull>();
			}
			if (Word == "true" || Word == "false")
			{
				return MakeShared<FJsonValueBoolean>(Word == "true");
			}
			char* End = nullptr;
			const double Number = std::strtod(Word.c_str(), &End);
			return End != Word.c_str() && *End == 0 ? TSharedPtr<FJsonValue>(MakeShared<FJsonValueNumber>(Number)) : nullptr;
		}

		std::u16string_view Rest;
	};
}

struct FJsonSerializer
{
	template <class CharType, class PrintPolicy>
	static bool Serialize(const TArray<TSharedPtr<FJsonValue>>& Values, const TSharedRef<TJsonWriter<CharType, PrintPolicy>>& Writer)
	{
		Stub::FJsonPrinter Printer;
		Printer(Values);
		*Writer->StubOut = Printer.Out.c_str();
		return true;
	}

	template <class CharType>
	static bool Deserialize(const TSharedRef<TJsonReader<CharType>>& Reader, TArray<TSharedPtr<FJsonValue>>& Out)
	{
		const TSharedPtr<FJsonValue> Value = Stub::FJsonParser(Reader->StubJson).Whole();
		Out = Value ? Value->AsArray() : TArray<TSharedPtr<FJsonValue>>();
		return Value.IsValid();
	}
};
