// url's IDNA for lfnet on Linux and Windows, where Chromium has no replacement for ICU (patches/0002): the same as
// iOS's (url/url_idna_icu_alternatives_ios.mm, which macOS takes through patches/0001). Hosts must be ASCII; the
// consumers' WHATWG URLs already hold them in Punycode, so a non-ASCII host is refused.

#include <string_view>

#include "base/strings/string_util.h"
#include "url/url_canon_internal.h"

namespace url {

bool IDNToASCII(std::u16string_view src, CanonOutputW* output) {
  if (base::IsStringASCII(src)) {
    output->Append(src);
    return true;
  }
  return false;
}

}  // namespace url
