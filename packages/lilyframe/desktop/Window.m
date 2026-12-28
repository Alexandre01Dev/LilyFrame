// macOS host. Embedded builds run Froglet's original main on a worker, leaving AppKit on the main thread.
#import <AppKit/AppKit.h>
#import <WebKit/WebKit.h>
#import <unistd.h>
#ifdef LILY_LOCAL_DATA
#import <sys/stat.h>

// Opt-in data apps keep their files across rebuilds. Window checks use their isolated working directory.
static void localData(BOOL checking) {
    umask(0077);
    if (!checking) {
        NSFileManager *files = NSFileManager.defaultManager;
        NSURL *base = [files URLsForDirectory:NSApplicationSupportDirectory inDomains:NSUserDomainMask].firstObject;
        NSString *name = NSBundle.mainBundle.bundleIdentifier;
        NSURL *folder = [base URLByAppendingPathComponent:name isDirectory:YES];
        if (!base || !name.length || ![files createDirectoryAtURL:folder withIntermediateDirectories:YES attributes:nil error:nil] ||
            ![files changeCurrentDirectoryPath:folder.path]) {
            fprintf(stderr, "LilyFrame: cannot open the application data directory.\n");
            exit(1);
        }
    }
    for (const char **key = (const char *[]){"LILY_DSN", "LILY_DRIVER", "LILY_PUBLIC_ORIGIN", "LILY_CERT", "LILY_KEY", NULL}; *key; key++)
        unsetenv(*key);
    setenv("LILY_ADDR", "127.0.0.1:0", 1);
    setenv("LILY_DEV_HTTP", "1", 1);
    setenv("LILY_SIGNUP", "1", 0);
}
#endif

static BOOL checking, started;
static NSURL *origin;
static WKWebView *view;
static NSWindow *window;

static void fail(NSString *reason) {
    fprintf(stderr, "LilyFrame: %s\n", reason.UTF8String);
    exit(1);
}

static BOOL local(NSURL *url) {
    return [url.host isEqual:@"127.0.0.1"] || [url.host isEqual:@"localhost"] || [url.host isEqual:@"[::1]"];
}

@interface LilyWindow : NSObject <NSWindowDelegate, WKNavigationDelegate, NSApplicationDelegate>
@end

@implementation LilyWindow
- (BOOL)applicationShouldTerminateAfterLastWindowClosed:(NSApplication *)app { return YES; }
- (void)webView:(WKWebView *)web decidePolicyForNavigationAction:(WKNavigationAction *)action
    decisionHandler:(void (^)(WKNavigationActionPolicy))decide {
    NSURL *url = action.request.URL;
    BOOL same = [url.scheme isEqual:origin.scheme] && [url.host isEqual:origin.host] &&
        (url.port == origin.port || [url.port isEqual:origin.port]);
    decide(same ? WKNavigationActionPolicyAllow : WKNavigationActionPolicyCancel);
}
- (void)webView:(WKWebView *)web didFailProvisionalNavigation:(WKNavigation *)token withError:(NSError *)error {
    if (checking) fail(error.localizedDescription);
    NSAlert *alert = [NSAlert alertWithError:error];
    [alert runModal];
    [NSApp terminate:nil];
}
- (void)webView:(WKWebView *)web didFinishNavigation:(WKNavigation *)token {
    if (!checking) return;
    [self checkPage:web];
}
- (void)checkPage:(WKWebView *)web {
    [web evaluateJavaScript:@"window.testErrors.length ? 'Error: ' + window.testErrors.join(' / ') : document.body.innerText"
          completionHandler:^(id value, NSError *error) {
        if (error) fail(error.localizedDescription);
        if ([value isKindOfClass:NSString.class] && [value hasPrefix:@"Error: "]) fail(value);
        NSString *expected = NSProcessInfo.processInfo.environment[@"LILY_EXPECT_TEXT"];
        if ([value isKindOfClass:NSString.class] && [value length] && (!expected.length || [value containsString:expected])) {
            printf("LilyFrame window ready: %s\n", [value UTF8String]);
            [NSApp terminate:nil];
        } else {
            dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 20*NSEC_PER_MSEC), dispatch_get_main_queue(), ^{
                [self checkPage:web];
            });
        }
    }];
}
@end

static void display(NSString *address) {
    started = YES;
    origin = [NSURL URLWithString:address];
    if (!origin.host.length || origin.user || origin.password ||
        !([origin.scheme isEqual:@"https"] || (local(origin) && [origin.scheme isEqual:@"http"])))
        fail(@"Choose an HTTPS server or a loopback HTTP address.");
#ifdef LILY_EMBEDDED
    if (!local(origin) || !origin.port) fail(@"Expected the embedded server's loopback address.");
#endif
    WKWebViewConfiguration *config = [WKWebViewConfiguration new];
    if (checking) {
        NSString *code = @"window.testErrors=[];addEventListener('error',e=>testErrors.push(e.message+' at '+e.filename+':'+e.lineno));addEventListener('unhandledrejection',e=>testErrors.push(String(e.reason)));";
        [config.userContentController addUserScript:[[WKUserScript alloc] initWithSource:code injectionTime:WKUserScriptInjectionTimeAtDocumentStart forMainFrameOnly:YES]];
    }
    config.websiteDataStore = [WKWebsiteDataStore nonPersistentDataStore];
    view = [[WKWebView alloc] initWithFrame:NSMakeRect(0,0,820,550) configuration:config];
    view.navigationDelegate = (LilyWindow *)NSApp.delegate;
    window = [[NSWindow alloc] initWithContentRect:view.frame
        styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskClosable|NSWindowStyleMaskResizable|NSWindowStyleMaskMiniaturizable
        backing:NSBackingStoreBuffered defer:NO];
    window.delegate = (LilyWindow *)NSApp.delegate;
    window.releasedWhenClosed = NO;
    window.contentView = view;
    window.title = NSProcessInfo.processInfo.processName;
    [window center];
    if (!checking) { [window makeKeyAndOrderFront:nil]; [NSApp activateIgnoringOtherApps:YES]; }
    [view loadRequest:[NSURLRequest requestWithURL:origin]];
}

#ifdef LILY_EMBEDDED
extern int main(int, char **);
int lily_main(int argc, char **argv) {
#else
int main(int argc, char **argv) {
#endif
    @autoreleasepool {
        checking = argc > 1 && strcmp(argv[1], "--check-window") == 0;
#ifdef LILY_LOCAL_DATA
        localData(checking);
#endif
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:checking ? NSApplicationActivationPolicyAccessory : NSApplicationActivationPolicyRegular];
        static LilyWindow *delegate;
        delegate = [LilyWindow new];
        NSApp.delegate = delegate;
        if (checking) {
            dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 15*NSEC_PER_SEC), dispatch_get_main_queue(), ^{
                fail(@"Window startup timed out.");
            });
        }
#ifdef LILY_EMBEDDED
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 15*NSEC_PER_SEC), dispatch_get_main_queue(), ^{
            if (!started) fail(@"Server startup timed out.");
        });
        // The generated entry prints its URL only after binding an OS-assigned port. No polling or second process.
        int pipefd[2], saved = dup(STDOUT_FILENO);
        if (saved < 0 || pipe(pipefd) || dup2(pipefd[1], STDOUT_FILENO) < 0) fail(@"Cannot create the ready channel.");
        close(pipefd[1]);
        setvbuf(stdout, NULL, _IONBF, 0);
        int reader = pipefd[0];
        dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
            @autoreleasepool {
                FILE *stream = fdopen(reader, "r");
                char line[256];
                if (!stream || !fgets(line, sizeof(line), stream)) fail(@"Server did not start.");
                if (dup2(saved, STDOUT_FILENO) < 0) fail(@"Cannot restore output.");
                close(saved);
                fclose(stream);
                NSString *url = [[NSString stringWithUTF8String:line] stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet];
                dispatch_async(dispatch_get_main_queue(), ^{ display(url); });
            }
        });
        dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
            @autoreleasepool {
                int status = main(1, argv);
                exit(status);
            }
        });
#else
        int index = checking ? 2 : 1;
        NSURL *address = [NSURL URLWithString:argc > index ? [NSString stringWithUTF8String:argv[index]] : @"http://127.0.0.1:8787/"];
        dispatch_async(dispatch_get_main_queue(), ^{ display(address.absoluteString); });
#endif
        [NSApp run];
    }
    return 0;
}
