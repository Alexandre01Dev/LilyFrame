#pragma once

enum class Result { Started, Missing, Old, Incomplete, InvalidPage, Failed, Cancelled };

namespace shared_runtime {
constexpr DWORD capacity = 32768;

struct Version {
    DWORD parts[3];
};

inline bool parse(const wchar_t* text, Version& value) {
    if (!text || lstrlenW(text) >= 32) return false;
    for (int i = 0; i != 3; ++i) {
        if (*text < L'0' || *text > L'9') return false;
        DWORD n = 0;
        do {
            DWORD digit = *text++ - L'0';
            if (n > (MAXDWORD - digit) / 10) return false;
            n = n * 10 + digit;
        } while (*text >= L'0' && *text <= L'9');
        value.parts[i] = n;
        if (i != 2 && *text++ != L'.') return false;
    }
    return *text == 0;
}

inline int compare(const Version& a, const Version& b) {
    for (int i = 0; i != 3; ++i) {
        if (a.parts[i] != b.parts[i]) return a.parts[i] < b.parts[i] ? -1 : 1;
    }
    return 0;
}

inline bool absolute(const wchar_t* s) {
    if (!s || !*s) return false;
    const bool drive = (s[0] >= L'A' && s[0] <= L'Z') || (s[0] >= L'a' && s[0] <= L'z');
    return drive && s[1] == L':' && (s[2] == L'\\' || s[2] == L'/');
}

inline bool join(wchar_t* out, const wchar_t* dir, const wchar_t* name) {
    const int n = lstrlenW(dir);
    if (!n || FAILED(StringCchCopyW(out, capacity, dir))) return false;
    if (dir[n - 1] != L'\\' && dir[n - 1] != L'/' &&
        FAILED(StringCchCatW(out, capacity, L"\\"))) return false;
    return SUCCEEDED(StringCchCatW(out, capacity, name));
}

inline bool isFile(const wchar_t* path) {
    const DWORD attributes = GetFileAttributesW(path);
    return attributes != INVALID_FILE_ATTRIBUTES && !(attributes & FILE_ATTRIBUTE_DIRECTORY);
}

struct File {
    HANDLE handle;
    explicit File(const wchar_t* path)
        : handle(CreateFileW(path, GENERIC_READ, FILE_SHARE_READ, nullptr, OPEN_EXISTING,
                             FILE_ATTRIBUTE_NORMAL, nullptr)) {}
    ~File() { if (handle != INVALID_HANDLE_VALUE) CloseHandle(handle); }

    bool read(void* buffer, DWORD count) const {
        DWORD bytes = 0;
        return handle != INVALID_HANDLE_VALUE &&
               ReadFile(handle, buffer, count, &bytes, nullptr) && bytes == count;
    }
};

inline bool readVersion(const wchar_t* path, Version& version, wchar_t (&text)[32]) {
    File file(path);
    char bytes[34];
    DWORD n = 0;
    if (file.handle == INVALID_HANDLE_VALUE ||
        !ReadFile(file.handle, bytes, sizeof(bytes), &n, nullptr) || n == sizeof(bytes)) return false;
    if (n && bytes[n - 1] == '\n') {
        --n;
        if (n && bytes[n - 1] == '\r') --n;
    }
    if (n >= 32) return false;
    for (DWORD i = 0; i != n; ++i) {
        if (bytes[i] == 0 || static_cast<unsigned char>(bytes[i]) > 127) return false;
        text[i] = bytes[i];
    }
    text[n] = 0;
    return parse(text, version);
}

// Inspect the image on disk. A candidate is never loaded into the launcher.
inline bool image64(const wchar_t* path, bool dll) {
    File file(path);
    IMAGE_DOS_HEADER dos;
    IMAGE_NT_HEADERS64 nt;
    if (!file.read(&dos, sizeof(dos)) || dos.e_magic != IMAGE_DOS_SIGNATURE ||
        dos.e_lfanew < static_cast<LONG>(sizeof(dos))) return false;
    LARGE_INTEGER offset;
    offset.QuadPart = dos.e_lfanew;
    return SetFilePointerEx(file.handle, offset, nullptr, FILE_BEGIN) &&
           file.read(&nt, sizeof(nt)) && nt.Signature == IMAGE_NT_SIGNATURE &&
           nt.FileHeader.Machine == IMAGE_FILE_MACHINE_AMD64 &&
           nt.FileHeader.SizeOfOptionalHeader >= sizeof(nt.OptionalHeader) &&
           nt.OptionalHeader.Magic == IMAGE_NT_OPTIONAL_HDR64_MAGIC &&
           (nt.FileHeader.Characteristics & IMAGE_FILE_EXECUTABLE_IMAGE) &&
           !!(nt.FileHeader.Characteristics & IMAGE_FILE_DLL) == dll;
}

// The largest paths live on the process heap. A file dialog can dispatch window
// messages while open, so every invocation keeps its own search state.
struct Search {
    wchar_t page[capacity], root[capacity], dir[capacity], path[capacity];
    wchar_t selected[capacity], command[capacity];
    const wchar_t* name;
    wchar_t* found;
    Version minimum, newest, old;
    bool lite, needsJS, incomplete;

    void inspect(const Version* folder = nullptr) {
        wchar_t label[32];
        Version version;
        if (!join(path, dir, L"runtime.version")) return;
        if (!isFile(path)) {
            if (folder || (join(path, dir, name) && isFile(path))) incomplete = true;
            return;
        }
        if (!readVersion(path, version, label) || (folder && compare(*folder, version) != 0)) {
            incomplete = true;
            return;
        }
        if (!join(path, dir, name) || !image64(path, false)) {
            incomplete = true;
            return;
        }
        if (compare(version, minimum) < 0) {
            if (!*found || compare(version, old) > 0) {
                old = version;
                StringCchCopyW(found, 32, label);
            }
            return;
        }
        // A version string alone cannot authorize an unknown executable.
        if (lstrcmpW(label, releaseVersion)) {
            incomplete = true;
            return;
        }
        if (*selected && compare(version, newest) <= 0) return;
        if ((!lite && (!join(path, dir, L"Engine.dll") || !image64(path, true))) ||
            (needsJS && (!join(path, dir, L"lilyframe_jsbridge.dll") || !image64(path, true)))) {
            incomplete = true;
            return;
        }
        newest = version;
        StringCchCopyW(selected, capacity, dir);
    }

    void scan(const wchar_t* variable) {
        const DWORD n = GetEnvironmentVariableW(variable, path, capacity);
        if (!n || n >= capacity || !absolute(path) ||
            !join(root, path, L"FrogLight\\runtimes") || !join(path, root, L"*")) return;
        WIN32_FIND_DATAW entry;
        const HANDLE listing = FindFirstFileW(path, &entry);
        if (listing == INVALID_HANDLE_VALUE) return;
        do {
            Version folder;
            if (!(entry.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) ||
                !parse(entry.cFileName, folder) || !join(path, root, entry.cFileName) ||
                !join(dir, path, L"win-x64")) continue;
            const DWORD attributes = GetFileAttributesW(dir);
            if (attributes != INVALID_FILE_ATTRIBUTES && (attributes & FILE_ATTRIBUTE_DIRECTORY))
                inspect(&folder);
        } while (FindNextFileW(listing, &entry));
        FindClose(listing);
    }

    Result launch(bool check) {
        // These are fully qualified file names. Neither can end with a slash
        // or contain a quote, so quoting each argument preserves spaces.
        if (!join(path, selected, name) ||
            FAILED(StringCchCopyW(command, capacity, L"\"")) ||
            FAILED(StringCchCatW(command, capacity, path)) ||
            FAILED(StringCchCatW(command, capacity, check ? L"\" --check-shared \"" : L"\" \"")) ||
            FAILED(StringCchCatW(command, capacity, page)) ||
            FAILED(StringCchCatW(command, capacity, L"\""))) return Result::Failed;
        // Keep the runtime on the same desktop even when the launcher exits
        // before the runtime creates its first window.
        STARTUPINFOW parent{}, startup{};
        GetStartupInfoW(&parent);
        startup.lpDesktop = parent.lpDesktop;
        startup.cb = sizeof(startup);
        if (check) {
            startup.dwFlags = STARTF_USESHOWWINDOW;
            startup.wShowWindow = SW_HIDE;
        }
        PROCESS_INFORMATION child{};
        if (!CreateProcessW(path, command, nullptr, nullptr, FALSE, CREATE_NO_WINDOW, nullptr,
                            selected, &startup, &child)) return Result::Failed;
        CloseHandle(child.hThread);
        Result result = Result::Started;
        if (check) {
            DWORD code = 0;
            const DWORD wait = WaitForSingleObject(child.hProcess, 30000);
            if (wait == WAIT_TIMEOUT) TerminateProcess(child.hProcess, ERROR_TIMEOUT);
            if (wait != WAIT_OBJECT_0 || !GetExitCodeProcess(child.hProcess, &code))
                result = Result::Failed;
            else if (code != 0)
                result = Result::InvalidPage;
        }
        CloseHandle(child.hProcess);
        return result;
    }

    Result run(const wchar_t* input, const wchar_t* required, HWND choose) {
        if (!input || !*input || !parse(required, minimum)) return Result::InvalidPage;
        const DWORD len = GetFullPathNameW(input, capacity, page, nullptr);
        if (!len || len >= capacity || !absolute(page) || !isFile(page) ||
            lstrcmpiW(PathFindExtensionW(page), L".lfb") != 0) return Result::InvalidPage;
        name = lite ? L"froglight-lite.exe" : L"froglight.exe";
        if (choose) {
            OPENFILENAMEW dialog{};
            dialog.lStructSize = sizeof(dialog);
            dialog.hwndOwner = choose;
            dialog.lpstrFilter = lite ? L"FrogLight Lite (froglight-lite.exe)\0froglight-lite.exe\0"
                                      : L"FrogLight (froglight.exe)\0froglight.exe\0";
            dialog.lpstrFile = dir;
            dialog.nMaxFile = capacity;
            dialog.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR |
                           OFN_EXPLORER | OFN_DONTADDTORECENT;
            if (!GetOpenFileNameW(&dialog))
                return CommDlgExtendedError() ? Result::Failed : Result::Cancelled;
            if (!absolute(dir) || !dialog.nFileOffset ||
                CompareStringOrdinal(dir + dialog.nFileOffset, -1, name, -1, TRUE) != CSTR_EQUAL)
                return Result::Incomplete;
            dir[dialog.nFileOffset] = 0;
            inspect();
        } else {
            SetLastError(ERROR_SUCCESS);
            DWORD n = GetEnvironmentVariableW(L"FROGLIGHT_RUNTIME_HOME", dir, capacity);
            if (!n && GetLastError() == ERROR_ENVVAR_NOT_FOUND) {
                scan(L"LOCALAPPDATA");
                scan(L"ProgramFiles");
            } else {
                // Even an empty or malformed override suppresses all other roots.
                if (!n || n >= capacity || !absolute(dir)) return Result::Missing;
                inspect();
            }
        }
        if (!*selected) {
            if (incomplete) return Result::Incomplete;
            return *found ? Result::Old : Result::Missing;
        }
        HANDLE verified[4]{};
        const unsigned mask = requirements(lite, needsJS);
        Result result = Result::Incomplete;
        for (int i = 0; i < 4; ++i) {
            if (!join(path, selected, parts[i].name)) goto finish;
            if (!(mask & (1u << i)) && (lite || i != 3 || !isFile(path))) continue;
            verified[i] = verifiedFile(path, parts[i]);
            if (verified[i] == INVALID_HANDLE_VALUE) goto finish;
        }
        result = launch(true);
        if (result == Result::Started) result = launch(false);
    finish:
        for (HANDLE f : verified) if (f && f != INVALID_HANDLE_VALUE) CloseHandle(f);
        return result;
    }
};
} // namespace shared_runtime

inline Result runShared(const wchar_t* page, bool lite, bool needsJS, const wchar_t* minimum,
                        HWND choose, wchar_t* found) {
    if (!found) return Result::Failed;
    *found = 0;
    auto* search = static_cast<shared_runtime::Search*>(
        HeapAlloc(GetProcessHeap(), HEAP_ZERO_MEMORY, sizeof(shared_runtime::Search)));
    if (!search) return Result::Failed;
    search->found = found;
    search->lite = lite;
    search->needsJS = needsJS;
    const Result result = search->run(page, minimum, choose);
    HeapFree(GetProcessHeap(), 0, search);
    return result;
}
