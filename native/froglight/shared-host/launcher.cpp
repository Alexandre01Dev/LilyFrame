// Windows entry point for a FrogLight page. The launcher contains the
// install policy and the entire prompt, including the Froglet illustration.
#define UNICODE
#define _UNICODE
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <objidl.h>
#include <shlobj.h>
#include <shlwapi.h>
#include <commdlg.h>
#include <shellapi.h>
#include <commctrl.h>
#include <strsafe.h>
#include <gdiplus.h>
#include <initializer_list>
#include "mascot.h"
#include "verify.h"
#include "runtime.h"
#include "install.h"

namespace {
using namespace Gdiplus;
constexpr int Width = 666, Height = 374;
constexpr UINT Installed = WM_APP + 1;
enum ButtonId { Accept = 101, Decline, Choose, Site, Close };
struct Button { int id, x, y, w, h; const wchar_t* label; HWND hwnd; };
Button buttons[] = {
    {Accept, 224, 240, 190, 45, L"Install"},
    {Decline, 424, 240, 186, 45, L"Not now"},
    {Choose, 30, 319, 230, 36, L"Choose a local runtime…"},
    {Site, 469, 319, 163, 36, L"Visit froglet.run"},
    {Close, 615, 14, 34, 34, L"Close"}
};
struct Model {
    wchar_t page[32768], dest[32768], source[32768];
    wchar_t app[96], minimum[32], found[32], title[96], message[300], details[130];
    bool lite, js, busy, offline, canInstall, damaged;
    unsigned mask;
    Result status;
} app;
float scale = 1.f;
HWND hover = nullptr;
int px(int n) { return int(n * scale + .5f); }

bool readRequest() {
    const DWORD n = GetModuleFileNameW(nullptr, app.page, ARRAYSIZE(app.page));
    if (!n || n >= ARRAYSIZE(app.page) || n < 5 || lstrcmpiW(app.page + n - 4, L".exe")) return false;
    app.page[n - 4] = 0;
    StringCchCopyNW(app.app, ARRAYSIZE(app.app), PathFindFileNameW(app.page), 50);
    if (FAILED(StringCchCatW(app.page, ARRAYSIZE(app.page), L".lfb"))) return false;
    const HRSRC res = FindResourceW(nullptr, MAKEINTRESOURCEW(417), RT_RCDATA);
    if (!res) return false;
    const DWORD length = SizeofResource(nullptr, res);
    const auto* data = static_cast<const BYTE*>(LockResource(LoadResource(nullptr, res)));
    if (!data || length < 12 || length > 38 || memcmp(data, "FLRQ1", 5) != 0 ||
        data[5] > 2 || data[length - 1] != 0) return false;
    app.lite = data[5] == 1;
    app.js = data[5] == 2;
    for (DWORD i = 6; i < length - 1; ++i) {
        if (data[i] == 0) return false;
        app.minimum[i - 6] = data[i];
    }
    shared_runtime::Version min{};
    return shared_runtime::parse(app.minimum, min);
}

Result launch(HWND choose = nullptr) {
    shared_runtime::File f(app.page);
    BYTE header[16];
    if (!f.read(header, sizeof header)) return Result::InvalidPage;
    if (!app.lite) {
        if (memcmp(header, "LFBUNDLE", 8) || memcmp(header + 12, "LFA1", 4)) return Result::InvalidPage;
    } else {
        LARGE_INTEGER offset;
        offset.QuadPart = -8;
        if (!SetFilePointerEx(f.handle, offset, nullptr, FILE_END) || !f.read(header, 8) ||
            memcmp(header, "FLSTAT01", 8)) return Result::InvalidPage;
    }
    return runShared(app.page, app.lite, app.js, app.minimum, choose, app.found);
}

void prepare() {
    using namespace shared_runtime;
    Version requested{}, current{};
    const bool versionOK = parse(app.minimum, requested) && parse(releaseVersion, current) &&
                           compare(current, requested) >= 0;
    app.mask = requirements(app.lite, app.js);
    app.damaged = false;
    wchar_t path[capacity];
    const DWORD len = GetEnvironmentVariableW(L"LOCALAPPDATA", path, capacity);
    const bool local = len && len < capacity && absolute(path) &&
        SUCCEEDED(StringCchPrintfW(app.dest, capacity, L"%s\\FrogLight\\runtimes\\%s\\win-x64", path, releaseVersion));
    const DWORD count = GetEnvironmentVariableW(L"FROGLIGHT_PACKAGE_HOME", app.source, capacity);
    app.offline = count != 0;
    if (!count) app.source[0] = 0;
    app.canInstall = local && versionOK && (!count || (count < capacity && absolute(app.source)));
    if (local) {
        for (int i = 0; i != 4; ++i) {
            const unsigned bit = 1u << i;
            if (!(app.mask & bit) && (app.lite || i != 3)) continue;
            if (!join(path, app.dest, parts[i].name) || !isFile(path)) continue;
            if (verifyPart(path, parts[i])) app.mask &= ~bit;
            else app.damaged = true;
        }
    }
    app.canInstall = app.canInstall && app.mask && !app.damaged;
    const bool onlyJS = app.mask == 8;
    const wchar_t* product = app.lite ? L"FrogLight Lite" : (app.js ? L"FrogLight with V8" : L"FrogLight");
    const wchar_t* heading = onlyJS ? L"Install JavaScript (V8)?" :
        (app.lite ? L"Install FrogLight Lite?" : L"Install FrogLight?");
    if (app.status == Result::Old) heading = L"Update required";
    if (!versionOK) heading = L"Newer version required";
    if (app.damaged) heading = L"Verification failed";
    StringCchCopyW(app.title, ARRAYSIZE(app.title), heading);
    if (app.damaged) {
        StringCchCopyW(app.message, ARRAYSIZE(app.message),
            L"A component failed verification. FrogLight will leave it in place and won’t run it.");
    } else if (!versionOK) {
        StringCchPrintfW(app.message, ARRAYSIZE(app.message),
            L"“%s” needs %s %s or later. This launcher only supports %s. Ask the app publisher for an update.",
            app.app, product, app.minimum, releaseVersion);
    } else if (app.status == Result::Old && *app.found) {
        StringCchPrintfW(app.message, ARRAYSIZE(app.message),
            L"“%s” needs %s %s. You have version %s.",
            app.app, product, releaseVersion, app.found);
    } else if (onlyJS) {
        StringCchPrintfW(app.message, ARRAYSIZE(app.message),
            L"“%s” uses JavaScript. Other FrogLight apps can use the same V8 engine once it’s installed.", app.app);
    } else {
        StringCchPrintfW(app.message, ARRAYSIZE(app.message),
            L"To open “%s”, you need %s %s.", app.app, product, releaseVersion);
    }
    DWORD total = 0;
    for (int i = 0; i != 4; ++i) if (app.mask & (1u << i)) total += parts[i].bytes;
    DWORD hundredths = (total + 5000) / 10000;
    if (app.canInstall)
        StringCchPrintfW(app.details, ARRAYSIZE(app.details), L"Windows x64    ·    %u.%02u MB    ·    %s",
                         hundredths / 100, hundredths % 100, app.offline ? L"Local folder" : L"froglet.run");
    else StringCchPrintfW(app.details, ARRAYSIZE(app.details), L"Windows x64    ·    %s    ·    v%s", product, app.minimum);
    buttons[0].label = app.canInstall ? (app.offline ? L"Install" : L"Install online") : L"Try again";
}

void site(HWND owner) {
    wchar_t url[384];
    StringCchPrintfW(url, ARRAYSIZE(url),
        L"https://froglet.run/download/runtime?os=windows&arch=x64&profile=%s&min=%s%s",
        app.lite ? L"lite" : L"full", app.minimum, app.js ? L"&js=1" : L"");
    if (reinterpret_cast<INT_PTR>(ShellExecuteW(owner, L"open", url, nullptr, nullptr, SW_SHOWNORMAL)) <= 32)
        MessageBoxW(owner, url, L"Download URL", MB_ICONINFORMATION);
}

constexpr ARGB ink = 0xff153d32, green = 0xff086049, muted = 0xff4a655d;
void label(Graphics& g, const wchar_t* value, float x, float y, float w, float h,
           float size, ARGB color, bool bold = false, bool center = false, bool wrap = false) {
    Font font(L"Segoe UI", size, bold ? FontStyleBold : FontStyleRegular, UnitPixel);
    SolidBrush brush{Color(color)};
    StringFormat format;
    format.SetAlignment(center ? StringAlignmentCenter : StringAlignmentNear);
    format.SetLineAlignment(wrap ? StringAlignmentNear : StringAlignmentCenter);
    format.SetFormatFlags(wrap ? StringFormatFlagsLineLimit : StringFormatFlagsNoWrap);
    format.SetTrimming(StringTrimmingEllipsisCharacter);
    g.DrawString(value, -1, &font, RectF(x,y,w,h), &format, &brush);
}

void rounded(Graphics& g, float x, float y, float w, float h, float radius, ARGB color) {
    GraphicsPath path;
    float d = radius * 2;
    path.AddArc(x,y,d,d,180.f,90.f);
    path.AddArc(x+w-d,y,d,d,270.f,90.f);
    path.AddArc(x+w-d,y+h-d,d,d,0.f,90.f);
    path.AddArc(x,y+h-d,d,d,90.f,90.f);
    path.CloseFigure();
    SolidBrush fill{Color(color)};
    g.FillPath(&fill, &path);
}

void paint(Graphics& g) {
    g.SetPageUnit(UnitPixel);
    g.SetSmoothingMode(SmoothingModeAntiAlias);
    g.SetTextRenderingHint(TextRenderingHintClearTypeGridFit);
    g.ScaleTransform(scale,scale);
    g.Clear(Color(0xffffffff));
    SolidBrush mint{Color(0xfff1f8ed)};
    g.FillEllipse(&mint, 20, 86, 175, 177);
    SolidBrush lime{Color(0xff86c440)}, gold{Color(0xffffd25a)}, dark{Color(ink)};
    g.FillEllipse(&lime, 25, 20, 22, 22);
    g.FillEllipse(&gold, 31, 23, 12, 12);
    g.FillEllipse(&dark, 34, 25, 7, 7);
    label(g, L"FrogLight", 53, 12, 175, 37, 17, ink, true);
    g.FillEllipse(&gold, 30, 105, 9, 9);
    g.FillEllipse(&lime, 182, 225, 7, 7);
    drawMascot(g, 50.f, 68.f, 130.f, 204.f);
    label(g, app.title, 220, 60, 427, 44, 26, ink, true);
    label(g, app.message, 221, 110, 404, 69, 16, muted, false, false, true);
    rounded(g, 224, 184, 386, 36, 8, 0xffeff6f2);
    SolidBrush accent{Color(green)};
    for (int i=0;i<4;i++) g.FillRectangle(&accent, 238+(i%2)*8, 195+(i/2)*8, 6, 6);
    label(g, app.details, 261, 184, 347, 36, 14, green);
    Pen line(Color(0xffe6ede8), 1.f);
    g.DrawLine(&line, 0, 309, Width, 309);
}

void paintButton(const DRAWITEMSTRUCT& d) {
    const auto id = d.CtlID;
    bool hot = hover == d.hwndItem, pushed = d.itemState & ODS_SELECTED;
    bool focused = (d.itemState & ODS_FOCUS) && !(d.itemState & ODS_NOFOCUSRECT);
    Graphics g(d.hDC);
    g.SetPageUnit(UnitPixel);
    g.SetTextRenderingHint(TextRenderingHintClearTypeGridFit);
    g.SetSmoothingMode(SmoothingModeAntiAlias);
    g.ScaleTransform(scale,scale);
    float w = d.rcItem.right/scale, h = d.rcItem.bottom/scale;
    SolidBrush white{Color(0xffffffff)};
    g.FillRectangle(&white,0.f,0.f,w,h);
    wchar_t text[64]{};
    GetWindowTextW(d.hwndItem, text, ARRAYSIZE(text));
    if (id == Accept) {
        rounded(g,0,0,w,h,10, app.busy ? 0xff658c80 : pushed ? 0xff043c2b : hot ? 0xff07785b : green);
        const bool arrow = !app.busy && app.canInstall;
        if (arrow) {
            Pen p(Color(0xffffffff),1.7f);
            p.SetLineCap(LineCapRound,LineCapRound,DashCapRound);
            float cx = app.offline ? 46.f : 23.f;
            g.DrawLine(&p,cx,15.f,cx,25.f);
            g.DrawLine(&p,cx-4,21.f,cx,25.f);
            g.DrawLine(&p,cx,25.f,cx+4,21.f);
            g.DrawLine(&p,cx-7,29.f,cx+7,29.f);
        }
        label(g,text,arrow?10.f:0.f,0,w,h,15,0xffffffff,true,true);
    } else if (id == Decline) {
        rounded(g,0,0,w,h,10,0xffd5e0dc);
        rounded(g,1,1,w-2,h-2,9,pushed ? 0xffe5eee8 : hot ? 0xfff2f7f4 : 0xffffffff);
        label(g,text,0,0,w,h,15,ink,true,true);
    } else if (id == Close) {
        if (hot) rounded(g,0,0,w,h,8,0xffedf4f0);
        Pen cross(Color(muted),1.65f);
        g.DrawLine(&cross,12,12,22,22);
        g.DrawLine(&cross,22,12,12,22);
    } else {
        if (hot) rounded(g,0,0,w,h,8,0xffedf4f0);
        label(g,text,0,0,w,h,14,hot ? green : muted,hot,true);
    }
    if (focused) {
        Pen p(Color(id==Accept ? 0xffffffff : green),1.f);
        p.SetDashStyle(DashStyleDot);
        g.DrawRectangle(&p,8.f,7.f,w-16,h-14);
    }
}

LRESULT CALLBACK mouse(HWND h,UINT m,WPARAM w,LPARAM l,UINT_PTR,DWORD_PTR) {
    if (m == WM_MOUSEMOVE && hover != h) {
        hover = h;
        TRACKMOUSEEVENT track{sizeof(track), TME_LEAVE, h, 0};
        TrackMouseEvent(&track);
        InvalidateRect(h,nullptr,FALSE);
    }
    if (m == WM_MOUSELEAVE) {
        if (hover == h) hover = nullptr;
        InvalidateRect(h,nullptr,FALSE);
    }
    if (m == WM_SETCURSOR) { SetCursor(LoadCursorW(nullptr, IDC_HAND)); return TRUE; }
    return DefSubclassProc(h,m,w,l);
}

void layout(HWND window) {
    for (auto& b : buttons) MoveWindow(b.hwnd,px(b.x),px(b.y),px(b.w),px(b.h),TRUE);
    InvalidateRect(window,nullptr,TRUE);
}

void refresh(HWND window) {
    SetWindowTextW(buttons[0].hwnd, app.busy ? L"Installing…" : buttons[0].label);
    for (auto& b:buttons) {
        EnableWindow(b.hwnd,!app.busy);
        InvalidateRect(b.hwnd,nullptr,TRUE);
    }
    InvalidateRect(window,nullptr,FALSE);
}

DWORD WINAPI download(void* context) {
    bool ok = installShared(app.dest, app.source, app.mask);
    PostMessageW(static_cast<HWND>(context), Installed, ok, 0);
    return 0;
}

void retry(HWND h, bool choose) {
    auto result = launch(choose ? h : nullptr);
    if (result == Result::Cancelled) return;
    if (result == Result::Started) { DestroyWindow(h); return; }
    app.status = result;
    prepare();
    if (result == Result::InvalidPage || result == Result::Failed) {
        MessageBoxW(h,L"FrogLight couldn’t verify or open this app. Check the .lfb file and the runtime.",
                    L"FrogLight",MB_ICONERROR);
        DestroyWindow(h);
        return;
    }
    if (choose || !app.canInstall)
        MessageBoxW(h,L"FrogLight couldn’t find a compatible runtime that passed verification.",L"FrogLight",MB_ICONINFORMATION);
    refresh(h);
}

LRESULT CALLBACK procedure(HWND h,UINT m,WPARAM w,LPARAM l) {
    switch (m) {
    case WM_CREATE:
        for (auto& b:buttons) {
            b.hwnd = CreateWindowExW(0,L"BUTTON",b.label,WS_CHILD|WS_VISIBLE|WS_TABSTOP|BS_OWNERDRAW,
                0,0,0,0,h,reinterpret_cast<HMENU>(static_cast<UINT_PTR>(b.id)),GetModuleHandleW(nullptr),nullptr);
            if (!b.hwnd) return -1;
            SetWindowSubclass(b.hwnd,mouse,1,0);
        }
        layout(h);
        return 0;
    case WM_DRAWITEM:
        paintButton(*reinterpret_cast<DRAWITEMSTRUCT*>(l));
        return TRUE;
    case WM_ERASEBKGND: return 1;
    case WM_PAINT: {
        PAINTSTRUCT ps{};
        HDC dc = BeginPaint(h,&ps);
        HDC back = CreateCompatibleDC(dc);
        HBITMAP buffer = CreateCompatibleBitmap(dc,px(Width),px(Height));
        auto old = SelectObject(back,buffer);
        { Graphics g(back); paint(g); }
        BitBlt(dc,0,0,px(Width),px(Height),back,0,0,SRCCOPY);
        SelectObject(back,old);
        DeleteObject(buffer);
        DeleteDC(back);
        EndPaint(h,&ps);
        return 0;
    }
    case WM_PRINTCLIENT: {
        Graphics g(reinterpret_cast<HDC>(w)); paint(g); return 0;
    }
    case WM_LBUTTONDOWN:
        if (HIWORD(l)<px(56)) SendMessageW(h,WM_NCLBUTTONDOWN,HTCAPTION,0);
        return 0;
    case WM_DPICHANGED: {
        auto* r = reinterpret_cast<RECT*>(l);
        scale = HIWORD(w)/96.f;
        SetWindowPos(h,nullptr,r->left,r->top,px(Width),px(Height),SWP_NOZORDER|SWP_NOACTIVATE);
        layout(h);
        return 0;
    }
    case WM_COMMAND:
        if (app.busy) return 0;
        switch (LOWORD(w)) {
        case Accept:
            if (!app.canInstall) { retry(h,false); return 0; }
            app.busy = true;
            refresh(h);
            if (auto thread = CreateThread(nullptr,0,download,h,0,nullptr)) CloseHandle(thread);
            else PostMessageW(h,Installed,FALSE,0);
            return 0;
        case Choose: retry(h,true); return 0;
        case Site: site(h); return 0;
        case Close: case Decline: case IDCANCEL: DestroyWindow(h); return 0;
        }
        break;
    case Installed:
        app.busy = false;
        if (w) {
            SetEnvironmentVariableW(L"FROGLIGHT_RUNTIME_HOME",app.dest);
            retry(h,false);
        } else {
            refresh(h);
            MessageBoxW(h, L"Installation stopped. The source is unavailable or a file failed verification. "
                           L"You can choose a local runtime instead.", L"FrogLight", MB_ICONWARNING);
        }
        return 0;
    case WM_CLOSE: if (!app.busy) DestroyWindow(h); return 0;
    case WM_DESTROY: PostQuitMessage(0); return 0;
    }
    return DefWindowProcW(h,m,w,l);
}
} // namespace

int WINAPI wWinMain(HINSTANCE instance,HINSTANCE,PWSTR,int show) {
    SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
    SetDllDirectoryW(L"");
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    for (auto key : {L"FROG_ENGINE", L"FROG_JSBRIDGE", L"FROG_WEBVIEW", L"FROGLIGHT_HOT", L"FROGLIGHT_FLETVM", L"FROGLIGHT_SWITCHES"})
        SetEnvironmentVariableW(key,nullptr);
    if (!readRequest()) {
        MessageBoxW(nullptr,L"To create a launcher, run FrogLight with --shared --build MyApp.exe.",L"FrogLight",MB_ICONINFORMATION);
        return 1;
    }
    app.status = launch();
    if (app.status == Result::Started) return 0;
    if (app.status == Result::InvalidPage || app.status == Result::Failed) {
        MessageBoxW(nullptr,app.status == Result::InvalidPage
            ? L"The .lfb file for this app is missing, damaged or incompatible."
            : L"The runtime couldn’t start.",L"FrogLight", MB_ICONERROR);
        return 2;
    }
    prepare();
    GdiplusStartupInput input;
    ULONG_PTR token{};
    if (GdiplusStartup(&token,&input,nullptr) != Ok) return 3;
    WNDCLASSW wc{};
    wc.lpfnWndProc = procedure;
    wc.style = CS_DROPSHADOW;
    wc.lpszClassName = L"FrogLightSharedPrompt";
    wc.hInstance = instance;
    wc.hCursor = LoadCursorW(nullptr,IDC_ARROW);
    if (!RegisterClassW(&wc)) return 4;
    scale = GetDpiForSystem()/96.f;
    RECT screen{};
    SystemParametersInfoW(SPI_GETWORKAREA,0,&screen,0);
    HWND h = CreateWindowExW(WS_EX_APPWINDOW|WS_EX_CONTROLPARENT, wc.lpszClassName,app.title,WS_POPUP|WS_CLIPCHILDREN,
        (screen.left+screen.right-px(Width))/2,(screen.top+screen.bottom-px(Height))/2,
        px(Width),px(Height),nullptr,nullptr,instance,nullptr);
    if (!h) return 5;
    ShowWindow(h, show);
    SetFocus(buttons[1].hwnd);
    MSG msg{};
    while (GetMessageW(&msg,nullptr,0,0)>0) {
        if (msg.message==WM_KEYDOWN && msg.wParam==VK_ESCAPE) { SendMessageW(h,WM_CLOSE,0,0); continue; }
        if (msg.message==WM_KEYDOWN && msg.wParam==VK_RETURN) {
            HWND focus = GetFocus();
            if (focus && GetParent(focus)==h) SendMessageW(focus,BM_CLICK,0,0);
            continue;
        }
        if (!IsDialogMessageW(h,&msg)) {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    GdiplusShutdown(token);
    return 0;
}
