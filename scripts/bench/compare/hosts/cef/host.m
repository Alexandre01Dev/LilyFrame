// The smallest CEF application for macOS: one window on the page it is given (PAGE). Its size is the page's, as in every
// host here (SIZE); PROFILE is the folder of its profile.
#import <Cocoa/Cocoa.h>
#include <dlfcn.h>
#include "cef127.h"

@protocol CrAppProtocol
- (BOOL)isHandlingSendEvent;
@end
@protocol CrAppControlProtocol <CrAppProtocol>
- (void)setHandlingSendEvent:(BOOL)handling;
@end
@interface HostApplication : NSApplication <CrAppControlProtocol> { BOOL handling; }
@end
@implementation HostApplication
- (BOOL)isHandlingSendEvent { return handling; }
- (void)setHandlingSendEvent:(BOOL)value { handling = value; }
- (void)sendEvent:(NSEvent *)event { BOOL before = handling; handling = YES; [super sendEvent:event]; handling = before; }
@end

static void *lib;
#define CALL(name, type) ((type)dlsym(lib, #name))
static void nothing(void *x) {}
static int yes(void *x) { return 1; }
#define BASE(T) {sizeof(T), nothing, yes, yes, yes}   // every object here lives as long as the process

static CefString text(NSString *s) {
  CefString out = {0}; const char *u = s.UTF8String;
  CALL(cef_string_utf8_to_utf16, int (*)(const char *, size_t, CefString *))(u, strlen(u), &out);
  return out;
}
static NSWindow *window;
static NSString *address;
static void let_go(CefBase *b) { if (b && b->release) b->release(b); }
static int (*version)(int);
static void on_load_end(void *self, CefBase *browser, CefBase *frame, int status) { printf("READY CEF %d, Chromium %d.%d.%d.%d\n", version(0), version(4), version(5), version(6), version(7)); fflush(stdout); let_go(browser); let_go(frame); }
static void on_title_change(void *self, CefBase *browser, const CefString *title) {
  NSString *t = title && title->str ? [NSString stringWithCharacters:title->str length:title->length] : @"";
  if ([t hasPrefix:@"BENCH"] || [t hasPrefix:@"Lantern: used"]) { printf("%s\n", t.UTF8String); fflush(stdout); }
  let_go(browser);
}
static CefDisplayHandler display = {.base = BASE(CefDisplayHandler), .on_title_change = on_title_change};
static CefDisplayHandler *get_display(void *self) { return &display; }
static CefLoadHandler load = {.base = BASE(CefLoadHandler), .on_load_end = on_load_end};
static CefLoadHandler *get_load(void *self) { return &load; }
static CefClient client = {.base = BASE(CefClient), .get_display_handler = get_display, .get_load_handler = get_load};

static void on_context_initialized(void *self) {
  NSDictionary *env = NSProcessInfo.processInfo.environment; NSArray *size = [env[@"SIZE"] ?: @"480x360" componentsSeparatedByString:@"x"];
  int width = [size.firstObject intValue], height = [size.lastObject intValue];
  window = [[NSWindow alloc] initWithContentRect:NSMakeRect(200, 200, width, height) styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable | NSWindowStyleMaskMiniaturizable | NSWindowStyleMaskResizable backing:NSBackingStoreBuffered defer:NO];
  window.title = @"Chat";
  CefWindowInfo info = {.bounds = {0, 0, width, height}, .parent_view = (__bridge void *)window.contentView};
  CefBrowserSettings settings = {.size = sizeof(CefBrowserSettings)};
  CefString url = text(address);
  int made = CALL(cef_browser_host_create_browser, int (*)(CefWindowInfo *, CefClient *, CefString *, CefBrowserSettings *, void *, void *))(&info, &client, &url, &settings, NULL, NULL);
  if (!made) { fprintf(stderr, "no browser was made\n"); exit(4); }
  if (![env[@"HIDDEN"] isEqual:@"1"]) { [window makeKeyAndOrderFront:nil]; [NSApp activateIgnoringOtherApps:YES]; }
}
static CefBrowserProcessHandler handler = {.base = BASE(CefBrowserProcessHandler), .on_context_initialized = on_context_initialized};
static CefBrowserProcessHandler *get_handler(void *self) { return &handler; }
static CefApp app = {.base = BASE(CefApp), .get_browser_process_handler = get_handler};

int main(int argc, char **argv) {
  @autoreleasepool {
    NSString *framework = [NSBundle.mainBundle.privateFrameworksPath stringByAppendingPathComponent:@"Chromium Embedded Framework.framework"];
    lib = dlopen([framework stringByAppendingPathComponent:@"Chromium Embedded Framework"].fileSystemRepresentation, RTLD_LAZY | RTLD_LOCAL | RTLD_FIRST);
    if (!lib) { fprintf(stderr, "%s\n", dlerror()); return 1; }
    const char *hash = CALL(cef_api_hash, const char *(*)(int))(1);
    version = CALL(cef_version_info, int (*)(int));
    printf("CEF %d.%d.%d Chromium %d.%d.%d.%d api %s\n", version(0), version(1), version(2), version(4), version(5), version(6), version(7), hash);
    if (strcmp(hash, "d3709fcbd6630817b73287083d5440bffffcfb0b")) { fprintf(stderr, "another CEF interface than the one written here\n"); return 3; }
    if (argc > 1 && !strcmp(argv[1], "--version")) return 0;
    [HostApplication sharedApplication];
    [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
    address = [NSURL fileURLWithPath:NSProcessInfo.processInfo.environment[@"PAGE"]].absoluteString;
    CefMainArgs args = {argc, argv};
    CefSettings settings = {.size = sizeof(CefSettings), .no_sandbox = 1};
    settings.root_cache_path = text(NSProcessInfo.processInfo.environment[@"PROFILE"]);
    settings.cache_path = settings.root_cache_path;
    if (!CALL(cef_initialize, int (*)(CefMainArgs *, CefSettings *, CefApp *, void *))(&args, &settings, &app, NULL)) { fprintf(stderr, "cef_initialize failed\n"); return 2; }
    CALL(cef_run_message_loop, void (*)(void))();
    CALL(cef_shutdown, void (*)(void))();
  }
  return 0;
}
