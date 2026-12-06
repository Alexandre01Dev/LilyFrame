// net/base/net_string_util.h for lfnet on Linux and Windows, where Chromium has no replacement for ICU
// (patches/0002). It decodes what the macOS build decodes (patches/0001): Latin-1, the charset //net names
// (kCharsetLatin1, for HTTP auth's realms and Content-Disposition's fallback). Any other charset is refused, as on
// macOS and iOS. Latin-1 gives every byte a character, all of them precomposed, so the UTF-8 is already NFC and
// nothing needs substituting.
//
// ToUpperUsingLocale upper-cases the user name NTLMv2 hashes (net/ntlm/ntlm.cc), the same whatever the user's locale
// (crbug.com/40674019, as patches/0001 keeps it on macOS): Windows' invariant locale on Windows; on Linux, the simple
// case mappings of the Latin, Greek and Cyrillic blocks, which cover the user names such a hash meets.

#include <string>
#include <string_view>

#include "base/strings/utf_string_conversions.h"
#include "build/build_config.h"
#include "net/base/net_string_util.h"

#if BUILDFLAG(IS_WIN)
#include <windows.h>
#endif

namespace net {

namespace {

bool IsLatin1(const char* charset) {
  return charset == kCharsetLatin1 || std::string_view(charset) == kCharsetLatin1;
}

std::u16string Latin1ToUTF16(std::string_view text) {
  std::u16string out;
  out.reserve(text.size());
  for (char c : text) {
    out.push_back(static_cast<char16_t>(static_cast<unsigned char>(c)));
  }
  return out;
}

#if !BUILDFLAG(IS_WIN)
int SimpleUpperCodePoint(int c) {
  if (c >= 'a' && c <= 'z') {
    return c - 0x20;
  }
  if (c < 0x80) {
    return c;
  }
  // Latin-1: à to þ except ÷; ÿ; µ (Greek mu).
  if (c >= 0xE0 && c <= 0xFE && c != 0xF7) {
    return c - 0x20;
  }
  if (c == 0xFF) {
    return 0x178;
  }
  if (c == 0xB5) {
    return 0x39C;
  }
  // Latin Extended-A: pairs, capital first, except where the block's order shifts. ı (dotless i) is I.
  if (c == 0x131) {
    return 'I';
  }
  if (c >= 0x100 && c <= 0x137 && c != 0x130) {
    return c & ~1;
  }
  if (c >= 0x139 && c <= 0x148) {
    return (c & 1) ? c : c - 1;
  }
  if (c >= 0x14A && c <= 0x177) {
    return c & ~1;
  }
  if (c == 0x17A || c == 0x17C || c == 0x17E) {
    return c - 1;
  }
  // Greek: α to ω (ς is a final σ: Σ); the accented ones.
  if (c >= 0x3B1 && c <= 0x3C9) {
    return c == 0x3C2 ? 0x3A3 : c - 0x20;
  }
  if (c == 0x3AC) {
    return 0x386;
  }
  if (c >= 0x3AD && c <= 0x3AF) {
    return c - 0x25;
  }
  if (c == 0x3CC) {
    return 0x38C;
  }
  if (c == 0x3CD || c == 0x3CE) {
    return c - 0x3F;
  }
  // Cyrillic: а to я, and ѐ to џ.
  if (c >= 0x430 && c <= 0x44F) {
    return c - 0x20;
  }
  if (c >= 0x450 && c <= 0x45F) {
    return c - 0x50;
  }
  return c;
}
#endif

}  // namespace

const char* const kCharsetLatin1 = "ISO-8859-1";

bool ConvertToUtf8(std::string_view text,
                   const char* charset,
                   std::string* output) {
  if (!IsLatin1(charset)) {
    return false;
  }
  *output = base::UTF16ToUTF8(Latin1ToUTF16(text));
  return true;
}

bool ConvertToUtf8AndNormalize(std::string_view text,
                               const char* charset,
                               std::string* output) {
  // Latin-1's characters are all precomposed: the UTF-8 is already NFC.
  return ConvertToUtf8(text, charset, output);
}

bool ConvertToUTF16(std::string_view text,
                    const char* charset,
                    std::u16string* output) {
  if (!IsLatin1(charset)) {
    return false;
  }
  *output = Latin1ToUTF16(text);
  return true;
}

bool ConvertToUTF16WithSubstitutions(std::string_view text,
                                     const char* charset,
                                     std::u16string* output) {
  // Every Latin-1 byte is a character: nothing to substitute.
  return ConvertToUTF16(text, charset, output);
}

bool ToUpperUsingLocale(std::u16string_view str, std::u16string* output) {
#if BUILDFLAG(IS_WIN)
  if (str.empty()) {
    output->clear();
    return true;
  }
  const std::wstring in(str.begin(), str.end());
  const int length = ::LCMapStringEx(LOCALE_NAME_INVARIANT, LCMAP_UPPERCASE, in.c_str(), static_cast<int>(in.size()),
                                     nullptr, 0, nullptr, nullptr, 0);
  if (length <= 0) {
    return false;
  }
  std::wstring out(static_cast<size_t>(length), L'\0');
  if (::LCMapStringEx(LOCALE_NAME_INVARIANT, LCMAP_UPPERCASE, in.c_str(), static_cast<int>(in.size()), out.data(),
                      length, nullptr, nullptr, 0) != length) {
    return false;
  }
  output->assign(out.begin(), out.end());
#else
  output->clear();
  output->reserve(str.size());
  for (char16_t c : str) {
    output->push_back(static_cast<char16_t>(SimpleUpperCodePoint(c)));
  }
#endif
  return true;
}

}  // namespace net
