#pragma once
#include <bcrypt.h>
#include "catalog.h"

// Verify only against the build's embedded entries. Hold the verified
// images open while the runtime checks and starts the page.
inline HANDLE verifiedFile(const wchar_t* path, const Part& part) {
    HANDLE f = CreateFileW(path, GENERIC_READ, FILE_SHARE_READ, nullptr, OPEN_EXISTING,
                          FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_SEQUENTIAL_SCAN, nullptr);
    if (f == INVALID_HANDLE_VALUE) return f;
    BY_HANDLE_FILE_INFORMATION info{};
    BCRYPT_ALG_HANDLE alg = nullptr;
    BCRYPT_HASH_HANDLE hash = nullptr;
    bool ok = GetFileInformationByHandle(f, &info) &&
        !(info.dwFileAttributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT)) &&
        info.nFileSizeHigh == 0 && info.nFileSizeLow == part.bytes &&
        BCryptOpenAlgorithmProvider(&alg, BCRYPT_SHA256_ALGORITHM, nullptr, 0) >= 0 &&
        BCryptCreateHash(alg, &hash, nullptr, 0, nullptr, 0, 0) >= 0;
    BYTE buffer[32768], digest[32];
    for (DWORD left = part.bytes; ok && left;) {
        DWORD read = 0;
        ok = ReadFile(f, buffer, left < sizeof(buffer) ? left : sizeof(buffer), &read, nullptr) &&
             read && BCryptHashData(hash, buffer, read, 0) >= 0;
        left -= read;
    }
    ok = ok && BCryptFinishHash(hash, digest, sizeof(digest), 0) >= 0 &&
         memcmp(digest, part.digest, sizeof(digest)) == 0;
    if (hash) BCryptDestroyHash(hash);
    if (alg) BCryptCloseAlgorithmProvider(alg, 0);
    if (ok) return f;
    CloseHandle(f);
    return INVALID_HANDLE_VALUE;
}

inline bool verifyPart(const wchar_t* path, const Part& part) {
    HANDLE f = verifiedFile(path, part);
    if (f == INVALID_HANDLE_VALUE) return false;
    CloseHandle(f);
    return true;
}

inline unsigned requirements(bool lite, bool js) {
    return lite ? 1u : js ? 14u : 6u;
}
