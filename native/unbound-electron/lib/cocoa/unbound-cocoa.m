// unbound-cocoa: the Cocoa side of Electron's main process, for unbound-electron's (lib/cocoa.cjs says why and when).
//
// Electron's main thread runs Cocoa's run loop: NSApplication's events, the main dispatch queue, run-loop timers and
// sources. A Node runs none of them, so a native addon's block sent to the main queue never ran, and a window it
// presented (a sheet, an alert, ASWebAuthenticationSession's sign-in) never drew. `pump` runs them once, without
// waiting, as often as lib/cocoa.cjs calls it from Node's own loop.
//
// Electron's getNativeWindowHandle() is the NSView of the window, in the main process: an addon presents its own UI
// over it (ASWebAuthenticationSession's presentation anchor is `view.window`). An unbound-electron window is drawn by
// FrogLight, another process; an anchor is a window of this process kept over it, transparent and passing every click
// through, whose content view stands for it. It is shown over the FrogLight window it stands for when it is asked for
// and when a sheet begins on it, and hidden again when the sheet ends.
#import <AppKit/AppKit.h>
#import <CoreGraphics/CoreGraphics.h>
#include <sys/socket.h>

#include "node-api.h"

@interface UnboundAnchorWindow : NSWindow
@end

@implementation UnboundAnchorWindow
// (A borderless window says no to both by default; a sheet's window and an app activated over it ask.)
- (BOOL)canBecomeKeyWindow {
  return YES;
}
- (BOOL)canBecomeMainWindow {
  return YES;
}
@end

static bool appStarted = false;
static NSMutableDictionary<NSNumber *, UnboundAnchorWindow *> *anchors;
/** An anchor's FrogLight process: the owner of the window it is kept over. */
static NSMutableDictionary<NSNumber *, NSNumber *> *owners;
static NSMutableDictionary<NSNumber *, NSArray *> *observers;
/** What lib/cocoa.cjs takes after a pump: { id, kind: 'sheet-begin' | 'sheet-end' }. */
static NSMutableArray<NSDictionary *> *events;
static double nextAnchor = 1;
static double probes = 0;

// ---- Node-API helpers ----

static size_t arguments(napi_env env, napi_callback_info info, napi_value *argv, size_t max) {
  size_t argc = max;
  if (napi_get_cb_info(env, info, &argc, argv, NULL, NULL) != 0) return 0;
  return argc < max ? argc : max;
}

static double number(napi_env env, size_t argc, napi_value *argv, size_t i, double fallback) {
  double d;
  if (i >= argc || napi_get_value_double(env, argv[i], &d) != 0) return fallback;
  return d;
}

static napi_value undefinedValue(napi_env env) {
  napi_value v;
  napi_get_undefined(env, &v);
  return v;
}

static napi_value nullValue(napi_env env) {
  napi_value v;
  napi_get_null(env, &v);
  return v;
}

static napi_value booleanValue(napi_env env, bool b) {
  napi_value v;
  napi_get_boolean(env, b, &v);
  return v;
}

static napi_value numberValue(napi_env env, double d) {
  napi_value v;
  napi_create_double(env, d, &v);
  return v;
}

static napi_value stringValue(napi_env env, NSString *s) {
  napi_value v;
  napi_create_string_utf8(env, s.UTF8String ?: "", NAPI_AUTO_LENGTH, &v);
  return v;
}

static napi_value rectValue(napi_env env, NSRect r) {
  napi_value o;
  napi_create_object(env, &o);
  napi_set_named_property(env, o, "x", numberValue(env, r.origin.x));
  napi_set_named_property(env, o, "y", numberValue(env, r.origin.y));
  napi_set_named_property(env, o, "width", numberValue(env, r.size.width));
  napi_set_named_property(env, o, "height", numberValue(env, r.size.height));
  return o;
}

// Both queries use Foundation and leave NSApplication and its run loop alone.
static napi_value SystemVersion(napi_env env, napi_callback_info info) {
  @autoreleasepool {
    NSOperatingSystemVersion v = NSProcessInfo.processInfo.operatingSystemVersion;
    if (v.majorVersion <= 0) return nullValue(env);
    NSString *version = [NSString stringWithFormat:@"%ld.%ld", (long)v.majorVersion, (long)v.minorVersion];
    if (v.patchVersion) version = [version stringByAppendingFormat:@".%ld", (long)v.patchVersion];
    return stringValue(env, version);
  }
}

static napi_value SystemDark(napi_env env, napi_callback_info info) {
  @autoreleasepool {
    // The global domain, like defaults read -g. An app's preference of the
    // same name must not override the system colour scheme.
    NSDictionary *defaults = [NSUserDefaults.standardUserDefaults persistentDomainForName:NSGlobalDomain];
    if (!defaults) return nullValue(env);
    return booleanValue(env, [defaults[@"AppleInterfaceStyle"] isEqual:@"Dark"]);
  }
}

// ---- Sockets ----

/** sendBuffer(fd, bytes): how much the socket `fd` takes before its reader has read any of it; false when it cannot. */
static napi_value SendBuffer(napi_env env, napi_callback_info info) {
  napi_value argv[2];
  size_t argc = 2;
  napi_get_cb_info(env, info, &argc, argv, NULL, NULL);
  int fd = (int)number(env, argc, argv, 0, -1);
  int bytes = (int)number(env, argc, argv, 1, 0);
  return booleanValue(env, fd >= 0 && bytes > 0 && setsockopt(fd, SOL_SOCKET, SO_SNDBUF, &bytes, sizeof bytes) == 0);
}

// ---- Coordinates ----
// Electron's (and the window server's) put the origin at the primary screen's top-left corner, y going down; Cocoa's
// at its bottom-left corner, y going up.

static CGFloat primaryHeight(void) {
  NSArray<NSScreen *> *screens = NSScreen.screens;
  return screens.count ? screens[0].frame.size.height : 0;
}

// On ProMotion the current display mode can report 0 Hz (variable refresh).
static double screenFrequency(NSScreen *screen) {
  if (@available(macOS 12.0, *)) {
    NSInteger maximum = screen.maximumFramesPerSecond;
    if (maximum > 0) return maximum;
  }
  CGDirectDisplayID display = [screen.deviceDescription[@"NSScreenNumber"] unsignedIntValue];
  CGDisplayModeRef mode = CGDisplayCopyDisplayMode(display);
  if (!mode) return 60;
  double rate = CGDisplayModeGetRefreshRate(mode);
  CGDisplayModeRelease(mode);
  return rate > 0 ? rate : 60;
}

// NSScreen.screens starts with the menu-bar display. mainScreen follows the key window instead.
// Reading these properties needs neither NSApplication nor a running event loop.
static napi_value Displays(napi_env env, napi_callback_info info) {
  @autoreleasepool {
    if (![NSThread isMainThread]) return nullValue(env);
    @try {
      napi_value list;
      napi_create_array(env, &list);
      uint32_t i = 0;
      for (NSScreen *screen in NSScreen.screens) {
        NSSize size = screen.frame.size; // logical points, including on scaled Retina displays
        napi_value entry;
        napi_create_object(env, &entry);
        napi_set_named_property(env, entry, "width", numberValue(env, size.width));
        napi_set_named_property(env, entry, "height", numberValue(env, size.height));
        napi_set_named_property(env, entry, "scale", numberValue(env, screen.backingScaleFactor));
        napi_set_named_property(env, entry, "hz", numberValue(env, screenFrequency(screen)));
        napi_set_named_property(env, entry, "main", booleanValue(env, i == 0));
        napi_set_named_property(env, entry, "name", stringValue(env, screen.localizedName));
        napi_set_element(env, list, i++, entry);
      }
      return list;
    } @catch (NSException *exception) {
      return nullValue(env);
    }
  }
}

static NSRect cocoaRect(double x, double y, double w, double h) {
  return NSMakeRect(x, primaryHeight() - y - h, w, h);
}

static NSRect electronRect(NSRect r) {
  return NSMakeRect(r.origin.x, primaryHeight() - r.origin.y - r.size.height, r.size.width, r.size.height);
}

// ---- The application ----

static void startApp(void) {
  if (appStarted) return;
  [NSApplication sharedApplication];
  // (An accessory: no Dock icon and no menu bar of its own, as the bundle it runs from says (LSUIElement); its windows
  // can still be shown and made key. A Node started outside a bundle is no app at all until it is said.)
  if (NSApp.activationPolicy != NSApplicationActivationPolicyAccessory) {
    [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];
  }
  [NSApp finishLaunching];
  anchors = [NSMutableDictionary dictionary];
  owners = [NSMutableDictionary dictionary];
  observers = [NSMutableDictionary dictionary];
  events = [NSMutableArray array];
  appStarted = true;
}

static void activateApp(void) {
  if (@available(macOS 14.0, *)) {
    [NSApp activate];
  } else {
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
    [NSApp activateIgnoringOtherApps:YES];
#pragma clang diagnostic pop
  }
}

// ---- Anchors ----

/** The front-most window on screen of process `pid`, at the normal level: its bounds (Electron's coordinates). */
static bool ownerWindow(pid_t pid, CGRect *bounds, CGWindowID *number) {
  if (pid <= 0) return false;
  CFArrayRef list = CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements,
                                               kCGNullWindowID);
  if (!list) return false;
  bool found = false;
  for (NSDictionary *info in (__bridge NSArray *)list) {
    if ([info[(__bridge id)kCGWindowOwnerPID] intValue] != pid) continue;
    if ([info[(__bridge id)kCGWindowLayer] intValue] != 0) continue;
    CGRect r;
    NSDictionary *b = info[(__bridge id)kCGWindowBounds];
    if (!b || !CGRectMakeWithDictionaryRepresentation((__bridge CFDictionaryRef)b, &r)) continue;
    if (r.size.width < 2 || r.size.height < 2) continue;
    *bounds = r;
    *number = [info[(__bridge id)kCGWindowNumber] unsignedIntValue];
    found = true;
    break;
  }
  CFRelease(list);
  return found;
}

/**
 * Shows the anchor: just above its owner's window, at its frame, when that is on screen (where Electron's window is, the
 * window a handle names); in front, where it was placed, otherwise. The window server has it once the run loop turns.
 */
static void showAnchor(NSNumber *key, NSWindow *w) {
  CGRect r;
  CGWindowID n;
  if (ownerWindow([owners[key] intValue], &r, &n)) {
    [w setFrame:cocoaRect(r.origin.x, r.origin.y, r.size.width, r.size.height) display:NO];
    [w orderWindow:NSWindowAbove relativeTo:(NSInteger)n];
  }
  if (!w.isVisible) [w orderFrontRegardless];
}

static UnboundAnchorWindow *anchorArgument(napi_env env, size_t argc, napi_value *argv, NSNumber **key) {
  if (!appStarted) return nil;
  NSNumber *k = @(number(env, argc, argv, 0, 0));
  if (key) *key = k;
  return anchors[k];
}

static napi_value StartApp(napi_env env, napi_callback_info info) {
  @autoreleasepool {
    startApp();
  }
  return booleanValue(env, true);
}

/** anchorCreate(pid): a new anchor (its number), hidden, for the window of FrogLight process `pid`. */
static napi_value AnchorCreate(napi_env env, napi_callback_info info) {
  napi_value argv[1];
  size_t argc = arguments(env, info, argv, 1);
  NSNumber *key = @(nextAnchor++);
  @autoreleasepool {
    startApp();
    UnboundAnchorWindow *w = [[UnboundAnchorWindow alloc] initWithContentRect:NSMakeRect(0, 0, 800, 600)
                                                                    styleMask:NSWindowStyleMaskBorderless
                                                                      backing:NSBackingStoreBuffered
                                                                        defer:YES];
    w.releasedWhenClosed = NO;
    w.opaque = NO;
    w.backgroundColor = NSColor.clearColor;
    w.hasShadow = NO;
    w.ignoresMouseEvents = YES;
    // (Never in Mission Control, the window cycle or the Window menu: it stands for a window that is there already.)
    w.collectionBehavior = NSWindowCollectionBehaviorTransient | NSWindowCollectionBehaviorIgnoresCycle |
                           NSWindowCollectionBehaviorFullScreenAuxiliary;
    w.excludedFromWindowsMenu = YES;
    w.animationBehavior = NSWindowAnimationBehaviorNone;
    anchors[key] = w;
    owners[key] = @((int)number(env, argc, argv, 0, 0));
    NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
    id begin = [center addObserverForName:NSWindowWillBeginSheetNotification
                                   object:w
                                    queue:nil
                               usingBlock:^(NSNotification *note) {
                                 NSWindow *anchor = anchors[key];
                                 if (!anchor) return;
                                 showAnchor(key, anchor);
                                 activateApp();
                                 [events addObject:@{@"id" : key, @"kind" : @"sheet-begin"}];
                               }];
    id end = [center addObserverForName:NSWindowDidEndSheetNotification
                                 object:w
                                  queue:nil
                             usingBlock:^(NSNotification *note) {
                               NSWindow *anchor = anchors[key];
                               if (!anchor) return;
                               if (!anchor.attachedSheet) [anchor orderOut:nil];
                               [events addObject:@{@"id" : key, @"kind" : @"sheet-end"}];
                             }];
    observers[key] = @[ begin, end ];
  }
  return numberValue(env, key.doubleValue);
}

/** anchorSetOwner(id, pid): the FrogLight process whose window the anchor stands for (it started again). */
static napi_value AnchorSetOwner(napi_env env, napi_callback_info info) {
  napi_value argv[2];
  size_t argc = arguments(env, info, argv, 2);
  NSNumber *key;
  if (anchorArgument(env, argc, argv, &key)) owners[key] = @((int)number(env, argc, argv, 1, 0));
  return undefinedValue(env);
}

/** anchorPlace(id, x, y, width, height): the anchor's frame, in Electron's coordinates (its window's bounds). */
static napi_value AnchorPlace(napi_env env, napi_callback_info info) {
  napi_value argv[5];
  size_t argc = arguments(env, info, argv, 5);
  @autoreleasepool {
    NSWindow *w = anchorArgument(env, argc, argv, NULL);
    double width = number(env, argc, argv, 3, 0), height = number(env, argc, argv, 4, 0);
    if (w && width > 0 && height > 0) {
      [w setFrame:cocoaRect(number(env, argc, argv, 1, 0), number(env, argc, argv, 2, 0), width, height) display:NO];
    }
  }
  return undefinedValue(env);
}

/** anchorShow(id): over its owner's window when that is on screen, where it was placed otherwise. */
static napi_value AnchorShow(napi_env env, napi_callback_info info) {
  napi_value argv[1];
  size_t argc = arguments(env, info, argv, 1);
  @autoreleasepool {
    NSNumber *key;
    NSWindow *w = anchorArgument(env, argc, argv, &key);
    if (w) showAnchor(key, w);
  }
  return undefinedValue(env);
}

/** anchorHide(id): hidden, unless a sheet is on it. */
static napi_value AnchorHide(napi_env env, napi_callback_info info) {
  napi_value argv[1];
  size_t argc = arguments(env, info, argv, 1);
  @autoreleasepool {
    NSWindow *w = anchorArgument(env, argc, argv, NULL);
    if (w && !w.attachedSheet) [w orderOut:nil];
  }
  return undefinedValue(env);
}

/** anchorClose(id): gone (its window was closed). A handle to it is no longer valid, as Electron's is not then. */
static napi_value AnchorClose(napi_env env, napi_callback_info info) {
  napi_value argv[1];
  size_t argc = arguments(env, info, argv, 1);
  @autoreleasepool {
    NSNumber *key;
    NSWindow *w = anchorArgument(env, argc, argv, &key);
    if (w) {
      for (id o in observers[key]) [NSNotificationCenter.defaultCenter removeObserver:o];
      [observers removeObjectForKey:key];
      [w orderOut:nil];
      [w close];
      [owners removeObjectForKey:key];
      [anchors removeObjectForKey:key];
    }
  }
  return undefinedValue(env);
}

/** anchorHandle(id): its content view, as Electron's getNativeWindowHandle() gives an NSView* (8 bytes). */
static napi_value AnchorHandle(napi_env env, napi_callback_info info) {
  napi_value argv[1];
  size_t argc = arguments(env, info, argv, 1);
  NSWindow *w = anchorArgument(env, argc, argv, NULL);
  if (!w) return nullValue(env);
  void *view = (__bridge void *)w.contentView;
  napi_value buffer;
  if (napi_create_buffer_copy(env, sizeof view, &view, NULL, &buffer) != 0) return nullValue(env);
  return buffer;
}

/** Does the window server show window `w` (not only AppKit's `isVisible`)? */
static bool onScreen(NSWindow *w) {
  if (w.windowNumber <= 0) return false;
  CFArrayRef list = CGWindowListCopyWindowInfo(kCGWindowListOptionIncludingWindow, (CGWindowID)w.windowNumber);
  if (!list) return false;
  bool shown = false;
  NSArray *infos = (__bridge NSArray *)list;
  if (infos.count) shown = [infos[0][(__bridge id)kCGWindowIsOnscreen] boolValue];
  CFRelease(list);
  return shown;
}

/**
 * describeHandle(buffer): what a handle names, when it is an anchor's view: { id, view (its class), inWindow, visible,
 * onScreen (the window server's word), frame (Electron's coordinates) }; null for any other value (never read through).
 */
static napi_value DescribeHandle(napi_env env, napi_callback_info info) {
  napi_value argv[1];
  size_t argc = arguments(env, info, argv, 1);
  void *data = NULL;
  size_t length = 0;
  if (argc < 1 || napi_get_buffer_info(env, argv[0], &data, &length) != 0 || length != sizeof(void *) || !appStarted) {
    return nullValue(env);
  }
  void *pointer;
  memcpy(&pointer, data, sizeof pointer);
  napi_value result = nullValue(env);
  @autoreleasepool {
    for (NSNumber *key in anchors) {
      NSWindow *w = anchors[key];
      if ((__bridge void *)w.contentView != pointer) continue;
      napi_create_object(env, &result);
      napi_set_named_property(env, result, "id", numberValue(env, key.doubleValue));
      napi_set_named_property(env, result, "view", stringValue(env, NSStringFromClass([w.contentView class])));
      napi_set_named_property(env, result, "inWindow", booleanValue(env, w.contentView.window == w));
      napi_set_named_property(env, result, "visible", booleanValue(env, w.isVisible));
      napi_set_named_property(env, result, "onScreen", booleanValue(env, onScreen(w)));
      napi_set_named_property(env, result, "frame", rectValue(env, electronRect(w.frame)));
      break;
    }
  }
  return result;
}

// ---- The run loop ----

/**
 * pump(): runs what is ready on the main thread's run loop, without waiting: the main dispatch queue, run-loop sources
 * and timers, and (once the application started) its events. Returns how much it ran, plus one while a window other
 * than an anchor is on screen (a sheet, a panel: input to come), for lib/cocoa.cjs to pace the next one.
 */
static napi_value Pump(napi_env env, napi_callback_info info) {
  double handled = 0;
  @autoreleasepool {
    for (int i = 0; i < 64; i++) {
      if (CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0, true) != kCFRunLoopRunHandledSource) break;
      handled++;
    }
    if (appStarted) {
      for (int i = 0; i < 256; i++) {
        NSEvent *e = [NSApp nextEventMatchingMask:NSEventMaskAny untilDate:nil inMode:NSDefaultRunLoopMode dequeue:YES];
        if (!e) break;
        [NSApp sendEvent:e];
        handled++;
      }
      [NSApp updateWindows];
      for (NSWindow *w in NSApp.windows) {
        if (w.isVisible && ![w isKindOfClass:UnboundAnchorWindow.class]) {
          handled++;
          break;
        }
      }
    }
  }
  return numberValue(env, handled);
}

/** takeEvents(): what happened on the anchors since the last call: [{ id, kind }]. */
static napi_value TakeEvents(napi_env env, napi_callback_info info) {
  napi_value list;
  napi_create_array(env, &list);
  if (!appStarted) return list;
  uint32_t i = 0;
  for (NSDictionary *e in events) {
    napi_value o;
    napi_create_object(env, &o);
    napi_set_named_property(env, o, "id", numberValue(env, [e[@"id"] doubleValue]));
    napi_set_named_property(env, o, "kind", stringValue(env, e[@"kind"]));
    napi_set_element(env, list, i++, o);
  }
  [events removeAllObjects];
  return list;
}

/** mainQueueProbe(): a block sent to the main dispatch queue, as an addon sends one; mainQueueProbes() counts those run. */
static napi_value MainQueueProbe(napi_env env, napi_callback_info info) {
  dispatch_async(dispatch_get_main_queue(), ^{
    probes++;
  });
  return undefinedValue(env);
}

static napi_value MainQueueProbes(napi_env env, napi_callback_info info) {
  return numberValue(env, probes);
}

static napi_value Init(napi_env env, napi_value exports) {
  struct {
    const char *name;
    napi_callback cb;
  } functions[] = {
      {"displays", Displays},
      {"systemVersion", SystemVersion},
      {"systemDark", SystemDark},
      {"sendBuffer", SendBuffer},
      {"startApp", StartApp},
      {"pump", Pump},
      {"takeEvents", TakeEvents},
      {"anchorCreate", AnchorCreate},
      {"anchorSetOwner", AnchorSetOwner},
      {"anchorPlace", AnchorPlace},
      {"anchorShow", AnchorShow},
      {"anchorHide", AnchorHide},
      {"anchorClose", AnchorClose},
      {"anchorHandle", AnchorHandle},
      {"describeHandle", DescribeHandle},
      {"mainQueueProbe", MainQueueProbe},
      {"mainQueueProbes", MainQueueProbes},
  };
  for (size_t i = 0; i < sizeof functions / sizeof functions[0]; i++) {
    napi_value fn;
    if (napi_create_function(env, functions[i].name, NAPI_AUTO_LENGTH, functions[i].cb, NULL, &fn) != 0) return NULL;
    napi_set_named_property(env, exports, functions[i].name, fn);
  }
  return exports;
}

UNBOUND_NAPI_MODULE(Init)
