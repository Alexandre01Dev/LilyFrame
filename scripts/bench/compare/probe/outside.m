// outside: times an application from outside, the same way whatever it is made with: a real event is posted to it, and the
// first image of its window that changed is waited for. Two macOS permissions are needed, which only the user can give:
// Screen & System Audio Recording (to see the window's images) and Accessibility (to post events to another program).
// This program never asks for them: without them it says so and stops.
//   outside check
//   outside <pid> <content width> <content height> click|letter|images <count or seconds> <x> <y> <region x y w h>
// Events go to that process only (CGEventPostToPid): the pointer does not move and no other window hears them.
#import <AppKit/AppKit.h>
#import <ScreenCaptureKit/ScreenCaptureKit.h>
#include <mach/mach_time.h>

static double ms(uint64_t t) { static mach_timebase_info_data_t b; if (!b.denom) mach_timebase_info(&b); return (double)t * b.numer / b.denom / 1e6; }
@interface Eye : NSObject <SCStreamOutput> { @public CGRect region; uint64_t last; NSMutableArray<NSNumber *> *changes; }
@end
@implementation Eye
- (void)stream:(SCStream *)stream didOutputSampleBuffer:(CMSampleBufferRef)sample ofType:(SCStreamOutputType)type {
  NSDictionary *info = ((__bridge NSArray *)CMSampleBufferGetSampleAttachmentsArray(sample, false)).firstObject;
  if ([info[SCStreamFrameInfoStatus] integerValue] != SCFrameStatusComplete) return;
  CVPixelBufferRef image = CMSampleBufferGetImageBuffer(sample); if (!image) return;
  CVPixelBufferLockBaseAddress(image, kCVPixelBufferLock_ReadOnly);
  const uint8_t *p = CVPixelBufferGetBaseAddress(image); size_t row = CVPixelBufferGetBytesPerRow(image), W = CVPixelBufferGetWidth(image), H = CVPixelBufferGetHeight(image);
  uint64_t sum = 1469598103934665603ULL;
  for (size_t y = MAX(0, region.origin.y); y < MIN(H, CGRectGetMaxY(region)); y++) for (size_t x = MAX(0, region.origin.x); x < MIN(W, CGRectGetMaxX(region)); x++) sum = (sum ^ *(const uint32_t *)(p + y * row + x * 4)) * 1099511628211ULL;
  CVPixelBufferUnlockBaseAddress(image, kCVPixelBufferLock_ReadOnly);
  if (sum != last) { last = sum; @synchronized(self) { [changes addObject:@(ms([info[SCStreamFrameInfoDisplayTime] unsignedLongLongValue]))]; } }
}
@end

static void post(pid_t pid, CGEventRef e) { CGEventPostToPid(pid, e); CFRelease(e); }
static void click(pid_t pid, CGPoint at) {
  for (int k = 0; k < 2; k++) { CGEventRef e = CGEventCreateMouseEvent(NULL, k ? kCGEventLeftMouseUp : kCGEventLeftMouseDown, at, kCGMouseButtonLeft); CGEventSetIntegerValueField(e, kCGMouseEventClickState, 1); post(pid, e); }
}
static void key(pid_t pid, UniChar c) { for (int k = 0; k < 2; k++) { CGEventRef e = CGEventCreateKeyboardEvent(NULL, 0, !k); CGEventKeyboardSetUnicodeString(e, 1, &c); post(pid, e); } }
static void pause_ms(double t) { [NSThread sleepForTimeInterval:t / 1000]; }

int main(int argc, char **argv) {
  @autoreleasepool {
    BOOL see = CGPreflightScreenCaptureAccess(), act = CGPreflightPostEventAccess();
    if (argc < 2 || !strcmp(argv[1], "check") || !see || !act) { printf("{\"screen\":%s,\"events\":%s}\n", see ? "true" : "false", act ? "true" : "false"); return see && act ? 0 : 77; }
    if (argc < 12) return 64;
    pid_t pid = atoi(argv[1]); double width = atof(argv[2]), height = atof(argv[3]); NSString *test = @(argv[4]); double count = atof(argv[5]); CGPoint at = {atof(argv[6]), atof(argv[7])};
    CGRect region = {{atof(argv[8]), atof(argv[9])}, {atof(argv[10]), atof(argv[11])}};
    __block SCWindow *window = nil; dispatch_semaphore_t done = dispatch_semaphore_create(0);
    [SCShareableContent getShareableContentExcludingDesktopWindows:YES onScreenWindowsOnly:YES completionHandler:^(SCShareableContent *all, NSError *e) {
      for (SCWindow *w in all.windows) if (w.owningApplication.processID == pid && w.frame.size.width >= width && w.frame.size.height >= height) window = w;
      dispatch_semaphore_signal(done);
    }]; dispatch_semaphore_wait(done, DISPATCH_TIME_FOREVER);
    if (!window) { fprintf(stderr, "no window of this process on the screen\n"); return 66; }
    double bar = window.frame.size.height - height, scale = 2; CGPoint point = {window.frame.origin.x + at.x, window.frame.origin.y + bar + at.y};
    SCStreamConfiguration *c = [SCStreamConfiguration new]; c.width = window.frame.size.width * scale; c.height = window.frame.size.height * scale; c.minimumFrameInterval = CMTimeMake(1, 240); c.queueDepth = 8; c.showsCursor = NO; c.pixelFormat = kCVPixelFormatType_32BGRA;
    Eye *eye = [Eye new]; eye->changes = [NSMutableArray array]; eye->region = CGRectMake(region.origin.x * scale, (region.origin.y + bar) * scale, region.size.width * scale, region.size.height * scale);
    SCStream *stream = [[SCStream alloc] initWithFilter:[[SCContentFilter alloc] initWithDesktopIndependentWindow:window] configuration:c delegate:nil]; NSError *error = nil;
    [stream addStreamOutput:eye type:SCStreamOutputTypeScreen sampleHandlerQueue:dispatch_queue_create("eye", DISPATCH_QUEUE_SERIAL) error:&error];
    [stream startCaptureWithCompletionHandler:^(NSError *e) { dispatch_semaphore_signal(done); }]; dispatch_semaphore_wait(done, DISPATCH_TIME_FOREVER); pause_ms(600);
    NSMutableArray *found = [NSMutableArray array]; int lost = 0;
    if ([test isEqual:@"images"]) {   // a steady wheel, one step an image, up then down
      @synchronized(eye) { [eye->changes removeAllObjects]; } double from = ms(mach_absolute_time());
      for (int k = 0; ms(mach_absolute_time()) - from < count * 1000; k++) { CGEventRef e = CGEventCreateScrollWheelEvent(NULL, kCGScrollEventUnitPixel, 1, (k / 600) % 2 ? -24 : 24); CGEventSetLocation(e, point); post(pid, e); pause_ms(1000.0 / 120); }
      @synchronized(eye) { for (NSUInteger k = 1; k < eye->changes.count; k++) [found addObject:@(round(([eye->changes[k] doubleValue] - [eye->changes[k - 1] doubleValue]) * 10) / 10)]; }
    } else for (int k = 0; k < (int)count; k++) {
      if ([test isEqual:@"click"]) { key(pid, 'a' + k % 26); pause_ms(180); }   // something to send
      @synchronized(eye) { [eye->changes removeAllObjects]; }
      double from = ms(mach_absolute_time()), seen = 0;
      if ([test isEqual:@"click"]) click(pid, point); else key(pid, 'a' + k % 26);
      while (!seen && ms(mach_absolute_time()) - from < 1500) { pause_ms(1); @synchronized(eye) { for (NSNumber *t in eye->changes) if (t.doubleValue >= from) { seen = t.doubleValue; break; } } }
      if (seen) [found addObject:@(round((seen - from) * 10) / 10)]; else lost++;
      pause_ms(260 + k * 37 % 90);
    }
    [stream stopCaptureWithCompletionHandler:^(NSError *e) { dispatch_semaphore_signal(done); }]; dispatch_semaphore_wait(done, DISPATCH_TIME_FOREVER);
    NSData *json = [NSJSONSerialization dataWithJSONObject:@{@"ms": found, @"lost": @(lost)} options:0 error:nil]; fwrite(json.bytes, 1, json.length, stdout); puts("");
  }
  return 0;
}
