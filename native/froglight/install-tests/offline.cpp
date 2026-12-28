// Offline Windows integration tests. No runtime is ever launched.
#define WIN32_LEAN_AND_MEAN
#define UNICODE
#define NOMINMAX
#include <windows.h>
#include <winhttp.h>
#include <commdlg.h>
#include <shlwapi.h>
#include <strsafe.h>
#include <filesystem>
#include <fstream>
#include <cstdio>
#include <stdexcept>
#include <string>
#include "verify.h"
#include "runtime.h"

namespace fs = std::filesystem;
using fs::path;
#define CHECK(expr) do { if (!(expr)) throw std::runtime_error(#expr); } while (0)

// Model another writer creating the second target after the first real rename.
static int collide = 0;
static BOOL publish(LPCWSTR from, LPCWSTR to, DWORD flags) {
    if (collide && --collide == 0) {
        CHECK(!fs::exists(to));
        std::ofstream(to) << "competing";
    }
    return MoveFileExW(from, to, flags);
}
static bool attemptedNetwork = false;
static HINTERNET noNetwork() { attemptedNetwork = true; return nullptr; }
#define MoveFileExW publish
#define WinHttpOpen(...) noNetwork()
#include "install.h"
#undef WinHttpOpen
#undef MoveFileExW

static std::string read(const path& p) {
    std::ifstream in(p, std::ios::binary);
    CHECK(in);
    return {std::istreambuf_iterator<char>(in), {}};
}

static void checkProfile(const path& dir, unsigned mask) {
    CHECK(read(dir / "runtime.version") == path(releaseVersion).string());
    int files = 1;
    for (unsigned i = 0; i < 4; ++i) {
        const path p = dir / parts[i].name;
        if (mask & (1u << i)) {
            CHECK(verifyPart(p.c_str(), parts[i]));
            ++files;
        } else CHECK(!fs::exists(p));
    }
    CHECK(std::distance(fs::directory_iterator(dir), fs::directory_iterator()) == files);
}

static void exercise(const path& root, const path& sdk) {
    const path local = root / L"Local privé", dest = local / "FrogLight" / "runtimes" /
                       releaseVersion / "win-x64";
    CHECK(fs::create_directory(local));
    CHECK(SetEnvironmentVariableW(L"LOCALAPPDATA", local.c_str()));
    CHECK(requirements(true, false) == 1 && requirements(false, false) == 6 &&
          requirements(false, true) == 14);
    CHECK(!installShared(dest.c_str(), sdk.c_str(), 0));
    CHECK(!installShared(dest.c_str(), sdk.c_str(), 16));
    CHECK(!installShared((local / ".." / "outside").c_str(), sdk.c_str(), 1));
    CHECK(!installShared(dest.c_str(), L"relative", 1));
    CHECK(fs::is_empty(local) && !fs::exists(root / "outside"));
    puts("PASS masks, destination boundary, relative kit");

    for (unsigned mask : {1u, 6u, 14u}) {
        CHECK(installShared(dest.c_str(), sdk.c_str(), mask));
        checkProfile(dest, mask);
        {
            // Deny writes and deletion on an existing, valid component.
            shared_runtime::File lock((dest / parts[mask == 1 ? 0 : 1].name).c_str());
            CHECK(lock.handle != INVALID_HANDLE_VALUE);
            CHECK(installShared(dest.c_str(), sdk.c_str(), mask));
        }
        checkProfile(dest, mask);
        printf("PASS fresh and repeat install mask %u\n", mask);
        fs::remove_all(dest);
        CHECK(fs::is_empty(dest.parent_path()));
    }

    const path bad = root / "bad", engine = bad / parts[2].name;
    CHECK(fs::create_directory(bad));
    for (unsigned i : {1u, 2u}) fs::copy_file(sdk / parts[i].name, bad / parts[i].name);
    {
        std::fstream f(engine, std::ios::binary | std::ios::in | std::ios::out);
        const int c = f.get();
        CHECK(c != EOF && f.seekp(0).put(char(c ^ 1)));
    }
    CHECK(fs::file_size(engine) == parts[2].bytes && !verifyPart(engine.c_str(), parts[2]));
    CHECK(!installShared((local / "fresh" / "sub" / "bin").c_str(), bad.c_str(), 6));
    CHECK(!fs::exists(local / "fresh"));
    CHECK(installShared(dest.c_str(), sdk.c_str(), 1));
    CHECK(!installShared(dest.c_str(), bad.c_str(), 6));
    checkProfile(dest, 1);
    puts("PASS changed same-size DLL, clean failure on fresh and existing destinations");

    collide = 2;
    CHECK(!installShared(dest.c_str(), sdk.c_str(), 6));
    const path other = dest / parts[1].name;
    CHECK(!collide && read(other) == "competing");
    CHECK(!installShared(dest.c_str(), sdk.c_str(), 6));
    CHECK(read(other) == "competing" && fs::remove(other));
    checkProfile(dest, 1);
    puts("PASS rollback after one publish, competing file preserved, overwrite denied");

    CHECK(installShared(dest.c_str(), sdk.c_str(), 6));
    checkProfile(dest, 7);
    std::ofstream(dest / "runtime.version") << "0.0.0";
    CHECK(!installShared(dest.c_str(), sdk.c_str(), 14));
    CHECK(read(dest / "runtime.version") == "0.0.0" && !fs::exists(dest / parts[3].name));
    for (const auto& entry : fs::recursive_directory_iterator(local))
        CHECK(entry.path().filename().wstring().find(L".froglight-") != 0);
    puts("PASS additive install, version conflict and no leftover staging directory");
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 || !shared_runtime::absolute(argv[1])) return 64;
    const path base = fs::canonical(argv[0]).parent_path();
    const path root = base / ("offline-" + std::to_string(GetCurrentProcessId()));
    if (!fs::create_directory(root) || fs::canonical(root).parent_path() != base) return 1;
    int rc = 0;
    try { exercise(root, argv[1]); CHECK(!attemptedNetwork); }
    catch (const std::exception& e) { fprintf(stderr, "FAIL %s\n", e.what()); rc = 1; }
    fs::remove_all(root);
    return rc;
}
