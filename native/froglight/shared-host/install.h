#pragma once
#include <winhttp.h>
#pragma comment(lib, "winhttp.lib")

// Called only after the user chooses installation. An explicit local kit never
// falls back to the network. The catalog and verifyPart come from the host.
namespace shared_install {
using shared_runtime::capacity;
using shared_runtime::join;

struct Web {
    HINTERNET h;
    ~Web() { if (h) WinHttpCloseHandle(h); }
};

inline bool transfer(HANDLE out, HANDLE file, HINTERNET request, DWORD left) {
    BYTE buffer[32768];
    for (;;) {
        DWORD n = 0, written = 0;
        // Probe EOF even on a chunked response. Never write past the catalog size.
        DWORD count = !left ? 1 : left < sizeof(buffer) ? left : sizeof(buffer);
        if (!(request ? WinHttpReadData(request, buffer, count, &n)
                      : ReadFile(file, buffer, count, &n, nullptr))) return false;
        if (!n) return !left;
        if (n > left || !WriteFile(out, buffer, n, &written, nullptr) || written != n)
            return false;
        left -= n;
    }
}

inline bool download(HANDLE out, const Part& part) {
    wchar_t url[256];
    if (FAILED(StringCchPrintfW(url, _countof(url), L"/download/runtime/%s/win-x64/%s",
                                releaseVersion, part.name))) return false;
    Web session{WinHttpOpen(L"FrogLight", WINHTTP_ACCESS_TYPE_NO_PROXY, nullptr, nullptr, 0)};
    if (!session.h || !WinHttpSetTimeouts(session.h, 10000, 10000, 30000, 30000)) return false;
    Web server{WinHttpConnect(session.h, L"froglet.run", INTERNET_DEFAULT_HTTPS_PORT, 0)};
    if (!server.h) return false;
    Web request{WinHttpOpenRequest(server.h, L"GET", url, nullptr, nullptr, nullptr,
                                   WINHTTP_FLAG_SECURE)};
    DWORD off = WINHTTP_DISABLE_AUTHENTICATION | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS;
    DWORD status = 0, size = sizeof(status);
    return request.h && WinHttpSetOption(request.h, WINHTTP_OPTION_DISABLE_FEATURE, &off, sizeof(off)) &&
           WinHttpSendRequest(request.h, nullptr, 0, nullptr, 0, 0, 0) &&
           WinHttpReceiveResponse(request.h, nullptr) &&
           WinHttpQueryHeaders(request.h, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                               nullptr, &status, &size, nullptr) && status == 200 &&
           transfer(out, nullptr, request.h, part.bytes);
}

inline bool localPath(const wchar_t* input, wchar_t* output) {
    if (!shared_runtime::absolute(input) || input[1] != L':') return false;
    DWORD n = GetFullPathNameW(input, capacity, output, nullptr);
    if (n < 3 || n >= capacity || output[1] != L':' || output[2] != L'\\') return false;
    if (n > 3 && output[n - 1] == L'\\') output[--n] = 0;
    for (DWORD i = 3; i < n; ++i) {
        if (output[i] == L':' || ((output[i] == L'.' || output[i] == L' ') &&
            (!output[i + 1] || output[i + 1] == L'\\'))) return false;
    }
    const wchar_t drive[] = {output[0], L':', L'\\', 0};
    UINT type = GetDriveTypeW(drive);
    return type == DRIVE_FIXED || type == DRIVE_REMOVABLE || type == DRIVE_CDROM ||
           type == DRIVE_RAMDISK;
}

inline HANDLE holdDirectory(const wchar_t* path) {
    HANDLE h = CreateFileW(path, FILE_READ_ATTRIBUTES, FILE_SHARE_READ | FILE_SHARE_WRITE,
                           nullptr, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS |
                           FILE_FLAG_OPEN_REPARSE_POINT, nullptr);
    BY_HANDLE_FILE_INFORMATION info;
    if (h == INVALID_HANDLE_VALUE) return nullptr;
    if (GetFileInformationByHandle(h, &info) && (info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY)
        && !(info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT)) return h;
    CloseHandle(h);
    SetLastError(ERROR_DIRECTORY);
    return nullptr;
}

// Pin each ancestor against renames. Only missing parents below LocalAppData
// may be created. A missing destination leaf will be published by one rename.
struct Tree {
    wchar_t path[capacity];
    struct { HANDLE h; DWORD created; } held[capacity / 2];
    DWORD count, leaf;
    bool missing;

    bool open(DWORD base = 0) {
        for (DWORD i = 3; path[i]; ) {
            leaf = i;
            while (path[i] && path[i] != L'\\') ++i;
            wchar_t next = path[i];
            path[i] = 0;
            auto& item = held[count++];
            item.h = holdDirectory(path);
            if (!item.h && base && i > base && GetLastError() == ERROR_FILE_NOT_FOUND) {
                if (!next) return missing = true;
                if (CreateDirectoryW(path, nullptr)) {
                    item.created = i;
                    item.h = holdDirectory(path);
                }
            }
            if (!item.h) return false;
            if (!next) return true;
            path[i++] = next;
        }
        return true;
    }

    void close(bool ok) {
        while (count) {
            const auto& item = held[--count];
            if (item.h) CloseHandle(item.h);
            if (!ok && item.created) {
                path[item.created] = 0;
                RemoveDirectoryW(path);
            }
        }
    }
};

constexpr unsigned marker = 4;
inline const wchar_t* name(unsigned i) {
    return i == marker ? L"runtime.version" : parts[i].name;
}

inline bool valid(const wchar_t* path, unsigned i) {
    DWORD attr = GetFileAttributesW(path);
    if (attr & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT)) return false;
    if (i != marker) return verifyPart(path, parts[i]);
    shared_runtime::Version v;
    wchar_t text[32];
    return shared_runtime::readVersion(path, v, text) && !lstrcmpW(text, releaseVersion);
}

struct Install {
    Tree dest, source;
    wchar_t stage[capacity], file[capacity], target[capacity];
    HANDLE held;
    bool staging;
    unsigned created, published;
    BY_HANDLE_FILE_INFORMATION owned[marker + 1];

    // A competing installer could have replaced a published file before a
    // later rename failed. Delete by handle only if it is still our file.
    void discard(unsigned i) {
        HANDLE h = CreateFileW(file, DELETE | FILE_READ_ATTRIBUTES, FILE_SHARE_READ | FILE_SHARE_WRITE,
                               nullptr, OPEN_EXISTING, FILE_FLAG_OPEN_REPARSE_POINT, nullptr);
        if (h == INVALID_HANDLE_VALUE) return;
        BY_HANDLE_FILE_INFORMATION now;
        if (GetFileInformationByHandle(h, &now) &&
            now.dwVolumeSerialNumber == owned[i].dwVolumeSerialNumber &&
            now.nFileIndexHigh == owned[i].nFileIndexHigh && now.nFileIndexLow == owned[i].nFileIndexLow) {
            FILE_DISPOSITION_INFO remove{TRUE};
            SetFileInformationByHandle(h, FileDispositionInfo, &remove, sizeof(remove));
        }
        CloseHandle(h);
    }

    bool fill(HANDLE out, unsigned i) {
        if (i == marker) {
            char text[32];
            int n = WideCharToMultiByte(CP_UTF8, 0, releaseVersion, -1, text, sizeof(text),
                                        nullptr, nullptr);
            DWORD written = 0;
            return n > 1 && WriteFile(out, text, n - 1, &written, nullptr) && written == DWORD(n - 1);
        }
        if (!*source.path) return download(out, parts[i]);
        if (!join(target, source.path, name(i))) return false;
        HANDLE in = CreateFileW(target, GENERIC_READ, FILE_SHARE_READ, nullptr, OPEN_EXISTING,
                                FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_SEQUENTIAL_SCAN, nullptr);
        if (in == INVALID_HANDLE_VALUE) return false;
        BY_HANDLE_FILE_INFORMATION info;
        bool ok = GetFileInformationByHandle(in, &info) &&
                  !(info.dwFileAttributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT)) &&
                  !info.nFileSizeHigh && info.nFileSizeLow == parts[i].bytes &&
                  transfer(out, in, nullptr, parts[i].bytes);
        CloseHandle(in);
        return ok;
    }

    bool prepare(unsigned i) {
        if (!join(file, stage, name(i))) return false;
        HANDLE out = CreateFileW(file, GENERIC_WRITE | DELETE, 0, nullptr, CREATE_NEW,
                                 FILE_ATTRIBUTE_NORMAL, nullptr);
        if (out == INVALID_HANDLE_VALUE) return false;
        if (!GetFileInformationByHandle(out, &owned[i])) {
            FILE_DISPOSITION_INFO remove{TRUE};
            SetFileInformationByHandle(out, FileDispositionInfo, &remove, sizeof(remove));
            CloseHandle(out);
            return false;
        }
        created |= 1u << i;
        bool ok = fill(out, i) && FlushFileBuffers(out);
        return CloseHandle(out) && ok && valid(file, i);
    }

    bool run(const wchar_t* dir, const wchar_t* kit, unsigned mask) {
        DWORD n = GetEnvironmentVariableW(L"LOCALAPPDATA", file, capacity);
        if (!n || n >= capacity || !localPath(file, target) || !localPath(dir, dest.path)) return false;
        n = lstrlenW(target);
        if (n <= 3 || dest.path[n] != L'\\' ||
            CompareStringOrdinal(target, n, dest.path, n, TRUE) != CSTR_EQUAL ||
            (*kit && (!localPath(kit, source.path) || !source.open())) || !dest.open(n)) return false;

        mask |= 1u << marker;
        for (unsigned i = 0; i <= marker; ++i) {
            if (!(mask & (1u << i))) continue;
            if (!join(target, dest.path, name(i))) return false;
            if (dest.missing) continue;
            if (GetFileAttributesW(target) == INVALID_FILE_ATTRIBUTES) {
                if (GetLastError() != ERROR_FILE_NOT_FOUND) return false;
            } else {
                if (!valid(target, i)) return false;
                mask &= ~(1u << i);
            }
        }
        if (!mask) return true;

        if (FAILED(StringCchPrintfW(stage, capacity, L"%.*s.froglight-%08lx-%08lx-%08lx",
                                     int(dest.leaf), dest.path, GetCurrentProcessId(),
                                     GetCurrentThreadId(), GetTickCount())) ||
            !lstrcmpiW(stage, dest.path) || !CreateDirectoryW(stage, nullptr)) return false;
        staging = true;
        held = holdDirectory(stage);
        if (!held) return false;
        for (unsigned i = 0; i <= marker; ++i)
            if ((mask & (1u << i)) && !prepare(i)) return false;

        if (dest.missing) {
            CloseHandle(held);
            held = nullptr;
            if (!MoveFileExW(stage, dest.path, MOVEFILE_WRITE_THROUGH)) return false;
            staging = false;
            return true;
        }
        // An existing directory may contain other runtimes. Rename each missing
        // file without replacement, DLLs before executables, version marker last.
        constexpr unsigned order[] = {3, 2, 1, 0, marker};
        for (unsigned i : order) {
            if (!(mask & (1u << i))) continue;
            if (!join(file, stage, name(i)) || !join(target, dest.path, name(i)) ||
                !MoveFileExW(file, target, MOVEFILE_WRITE_THROUGH)) return false;
            published |= 1u << i;
        }
        return true;
    }

    void close(bool ok) {
        if (staging) {
            for (unsigned i = 0; !ok && i <= marker; ++i) {
                if (!(created & (1u << i))) continue;
                if (join(file, published & (1u << i) ? dest.path : stage, name(i))) discard(i);
            }
            if (held) CloseHandle(held);
            RemoveDirectoryW(stage);
        }
        source.close(ok);
        dest.close(ok);
    }
};
} // namespace shared_install

inline bool installShared(const wchar_t* dest, const wchar_t* source, unsigned mask) {
    if (!source || !mask || mask > 15) return false;
    auto* job = static_cast<shared_install::Install*>(
        HeapAlloc(GetProcessHeap(), HEAP_ZERO_MEMORY, sizeof(shared_install::Install)));
    if (!job) return false;
    const bool ok = job->run(dest, source, mask);
    job->close(ok);
    HeapFree(GetProcessHeap(), 0, job);
    return ok;
}
