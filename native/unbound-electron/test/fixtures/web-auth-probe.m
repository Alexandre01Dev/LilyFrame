// A native addon that signs in as Electron apps' own addons do on macOS (Claude desktop's AuthRequest, for one):
// ASWebAuthenticationSession, presented over the window whose getNativeWindowHandle() it is given (an NSView*, the
// presentation anchor being its window). test/cocoa.test.cjs builds it and runs it against a page of its own; it is no
// part of unbound-electron.
#import <AppKit/AppKit.h>
#import <AuthenticationServices/AuthenticationServices.h>

#include "node-api.h"

@interface ProbeAnchor : NSObject <ASWebAuthenticationPresentationContextProviding>
@property(strong) NSView *view;
@end

@implementation ProbeAnchor
- (ASPresentationAnchor)presentationAnchorForWebAuthenticationSession:(ASWebAuthenticationSession *)session {
  return self.view.window;
}
@end

static ASWebAuthenticationSession *session;
static ProbeAnchor *anchor;
static NSString *outcome; // the callback URL, or "error: …"

static napi_value value(napi_env env, NSString *s) {
  napi_value v;
  if (!s) {
    napi_get_null(env, &v);
    return v;
  }
  napi_create_string_utf8(env, s.UTF8String, NAPI_AUTO_LENGTH, &v);
  return v;
}

static NSString *string(napi_env env, napi_value v) {
  char buf[4096];
  size_t n = 0;
  if (napi_get_value_string_utf8(env, v, buf, sizeof buf, &n) != 0) return nil;
  return [[NSString alloc] initWithBytes:buf length:n encoding:NSUTF8StringEncoding];
}

/** start(url, scheme, handle, ephemeral): the session's start; "started", or why not. */
static napi_value Start(napi_env env, napi_callback_info info) {
  napi_value argv[4];
  size_t argc = 4;
  napi_get_cb_info(env, info, &argc, argv, NULL, NULL);
  void *data = NULL;
  size_t length = 0;
  if (argc < 4 || napi_get_buffer_info(env, argv[2], &data, &length) != 0 || length != sizeof(void *)) {
    return value(env, @"not a native window handle");
  }
  void *pointer;
  memcpy(&pointer, data, sizeof pointer);
  if (!pointer) return value(env, @"null native window handle");
  bool ephemeral = false;
  napi_get_value_bool(env, argv[3], &ephemeral);
  outcome = nil;
  anchor = [ProbeAnchor new];
  anchor.view = (__bridge NSView *)pointer;
  if (![anchor.view isKindOfClass:NSView.class]) return value(env, @"not a native window handle");
  session = [[ASWebAuthenticationSession alloc] initWithURL:[NSURL URLWithString:string(env, argv[0])]
                                          callbackURLScheme:string(env, argv[1])
                                          completionHandler:^(NSURL *url, NSError *error) {
                                            outcome = url ? url.absoluteString
                                                          : [NSString stringWithFormat:@"error: %@ %ld",
                                                                                       error.domain, (long)error.code];
                                          }];
  session.presentationContextProvider = anchor;
  session.prefersEphemeralWebBrowserSession = ephemeral;
  return value(env, [session start] ? @"started" : @"Failed to start authentication session");
}

/** outcome(): the callback URL once the session ended, "error: …" when it failed, null while it runs. */
static napi_value Outcome(napi_env env, napi_callback_info info) {
  return value(env, outcome);
}

static napi_value Cancel(napi_env env, napi_callback_info info) {
  [session cancel];
  napi_value v;
  napi_get_undefined(env, &v);
  return v;
}

static napi_value Init(napi_env env, napi_value exports) {
  napi_value fn;
  napi_create_function(env, "start", NAPI_AUTO_LENGTH, Start, NULL, &fn);
  napi_set_named_property(env, exports, "start", fn);
  napi_create_function(env, "outcome", NAPI_AUTO_LENGTH, Outcome, NULL, &fn);
  napi_set_named_property(env, exports, "outcome", fn);
  napi_create_function(env, "cancel", NAPI_AUTO_LENGTH, Cancel, NULL, &fn);
  napi_set_named_property(env, exports, "cancel", fn);
  return exports;
}

UNBOUND_NAPI_MODULE(Init)
