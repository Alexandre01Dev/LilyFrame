/*
 * metal --check: the engine of metal.mm, with a texture in place of the window's and a script in place of the user. Events
 * are NSEvents given to the stage's own methods, frames are made by drawIn:page:. Included by metal.mm. In the environment,
 * NO_FROG=1: the page in Froglet is not checked, only the input of menu.html.
 */
#include "../c/check_site.h"

static int failures;

@implementation Stage (Check)

- (BOOL)expect:(BOOL)right that:(NSString *)what {
    printf("%s  %s\n", right ? "ok    " : "FAILED", what.UTF8String);
    failures += !right;
    return right;
}

- (void)screenOf:(NSSize)points scale:(CGFloat)scale {
    _checkScale = scale;
    [self.window setContentSize:points];
    [self resized];
}

/* A frame drawn in a texture and read back: rows from the top, BGRA. */
- (std::vector<uint8_t>)drawn:(BOOL)withPage {
    const NSUInteger width = (NSUInteger)self.pixels.width, height = (NSUInteger)self.pixels.height;
    MTLTextureDescriptor *made = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatBGRA8Unorm
                                                                                    width:width
                                                                                   height:height
                                                                                mipmapped:NO];
    made.usage = MTLTextureUsageRenderTarget;
    made.storageMode = MTLStorageModePrivate;
    id<MTLTexture> target = [_device newTextureWithDescriptor:made];
    id<MTLBuffer> bytes = [_device newBufferWithLength:width * height * 4 options:MTLResourceStorageModeShared];
    id<MTLCommandBuffer> commands = [self drawIn:target page:withPage];
    id<MTLBlitCommandEncoder> copy = [commands blitCommandEncoder];
    [copy copyFromTexture:target
                     sourceSlice:0
                     sourceLevel:0
                    sourceOrigin:MTLOriginMake(0, 0, 0)
                      sourceSize:MTLSizeMake(width, height, 1)
                        toBuffer:bytes
               destinationOffset:0
          destinationBytesPerRow:width * 4
        destinationBytesPerImage:width * height * 4];
    [copy endEncoding];
    [commands commit];
    [commands waitUntilCompleted];
    if (commands.status != MTLCommandBufferStatusCompleted) [self expect:NO that:commands.error.localizedDescription];
    const uint8_t *first = (const uint8_t *)bytes.contents;
    return std::vector<uint8_t>(first, first + width * height * 4);
}

/* Until the page has answered all it was given, and the game all the page asked, on the main thread. */
- (void)settle {
    for (int i = 0; i < 2; i++) {
        LFE(view_wait(_page, LFE_WAIT_IDLE, 20000));
        /* (One pass may leave a part of what waits for this thread.) */
        for (int pass = 0; pass < 100 && CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0, true) == kCFRunLoopRunHandledSource; pass++) {}
    }
    /* What the game did last is drawn too. */
    LFE(view_wait(_page, LFE_WAIT_IDLE, 20000));
    [self listen];
}

/* The left button or the pointer (type) at a point given in the page's CSS pixels, as AppKit would tell it. */
- (void)act:(NSEventType)type x:(CGFloat)x y:(CGFloat)y {
    const NSPoint at = [self convertPoint:NSMakePoint(_pageLeft + x, _pageTop + y) toView:nil];
    NSEvent *e = [NSEvent mouseEventWithType:type location:at modifierFlags:0 timestamp:0 windowNumber:self.window.windowNumber
                                     context:nil eventNumber:0 clickCount:1 pressure:1];
    if (type == NSEventTypeLeftMouseDown) [self mouseDown:e];
    else if (type == NSEventTypeLeftMouseUp) [self mouseUp:e];
    else [self mouseMoved:e];
}

- (void)clickX:(CGFloat)x y:(CGFloat)y {
    [self act:NSEventTypeMouseMoved x:x y:y];
    [self act:NSEventTypeLeftMouseDown x:x y:y];
    [self act:NSEventTypeLeftMouseUp x:x y:y];
    [self settle];
}

/* Every pixel of the frame is page + scene * (1 - alpha), from the page's own picture and the scene drawn alone. Answers the
 * frame. */
- (std::vector<uint8_t>)checkDrawing {
    const std::vector<uint8_t> both = [self drawn:YES], scene = [self drawn:NO];
    std::vector<uint8_t> picture((size_t)_picture.width * _picture.height * 4);
    lfe_frame f = {};
    f.size = sizeof f;
    LFE(view_copy_pixels(_page, &f, picture.data(), picture.size()));
    [self expect:f.number == _picture.number && f.width == _picture.width that:@"the frame has the page's last picture"];
    const int width = (int)self.pixels.width, height = (int)self.pixels.height;
    const int left = (int)round(_pageLeft * _scale), top = (int)round(_pageTop * _scale);
    int worst = 0;
    for (int y = 0; y < height; y++)
        for (int x = 0; x < width; x++) {
            const uint8_t none[4] = {}, *s = &scene[(size_t)(y * width + x) * 4], *b = &both[(size_t)(y * width + x) * 4];
            const bool inside = x >= left && x < left + (int)_picture.width && y >= top && y < top + (int)_picture.height;
            const uint8_t *p = inside ? &picture[((size_t)(y - top) * _picture.width + (size_t)(x - left)) * 4] : none;
            for (int c = 0; c < 3; c++) worst = std::max(worst, std::abs(p[c] + (s[c] * (255 - p[3]) + 127) / 255 - b[c]));
        }
    printf("        worst difference %d of 255\n", worst);
    [self expect:worst <= 1 that:@"every pixel is page + scene * (1 - alpha)"];
    return both;
}

/* A pixel of a new frame, at a point in the page's CSS pixels. */
- (BOOL)colourAtX:(CGFloat)x y:(CGFloat)y is:(uint32_t)rgb {
    const std::vector<uint8_t> frame = [self drawn:YES];
    const size_t column = (size_t)((_pageLeft + x) * _scale), row = (size_t)((_pageTop + y) * _scale);
    const uint8_t *p = &frame[(row * (size_t)self.pixels.width + column) * 4];
    return std::abs(p[2] - (int)(rgb >> 16)) <= 2 && std::abs(p[1] - (int)(rgb >> 8 & 255)) <= 2 && std::abs(p[0] - (int)(rgb & 255)) <= 2;
}

/* Until the bar has this colour, ten seconds at most: a saved file is seen after a moment. */
- (BOOL)barBecomes:(uint32_t)rgb {
    for (int i = 0; i < 1000; i++) {
        if ([self colourAtX:20 y:49 is:rgb]) return YES;
        usleep(10000);
        [self listen];
    }
    return NO;
}

- (void)timeCalls {
    const int calls = 1000, changes = 20;
    lfe_frame f = {};
    f.size = sizeof f;
    f.kind = LFE_SURFACE_METAL_TEXTURE;
    f.device = (__bridge void *)_device;
    double start = CACurrentMediaTime(), changed = 0;
    for (int i = 0; i < calls; i++)
        if (lfe.view_acquire(_page, &f) == LFE_OK) lfe.view_release(f.token);
    const double same = CACurrentMediaTime() - start;
    int taken = 0;
    for (int i = 0; i < changes; i++) {
        LFE(view_set_int(_page, "health", 50 + i));
        LFE(view_wait(_page, LFE_WAIT_IDLE, 20000));
        f.since = f.number;
        start = CACurrentMediaTime();
        if (lfe.view_acquire(_page, &f) != LFE_OK) continue;
        changed += CACurrentMediaTime() - start;
        taken++;
        lfe.view_release(f.token);
    }
    game_show(_page);
    [self settle];
    [self expect:taken == changes that:@"every change of the health is a new picture"];
    printf("        lfe_view_acquire: %.2f us for the same picture, %.0f us for a new one of %u by %u pixels\n",
           same * 1e6 / calls, changed * 1e6 / std::max(taken, 1), _picture.width, _picture.height);
}

- (BOOL)save:(const std::vector<uint8_t> &)frame to:(NSString *)file {
    const size_t width = (size_t)self.pixels.width, height = (size_t)self.pixels.height;
    CGColorSpaceRef colors = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef drawn = CGBitmapContextCreate((void *)frame.data(), width, height, 8, width * 4, colors,
                                               (CGBitmapInfo)kCGImageAlphaNoneSkipFirst | kCGBitmapByteOrder32Little);
    CGImageRef image = CGBitmapContextCreateImage(drawn);
    NSBitmapImageRep *made = [[NSBitmapImageRep alloc] initWithCGImage:image];
    NSData *png = [made representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
    CGImageRelease(image);
    CGContextRelease(drawn);
    CGColorSpaceRelease(colors);
    return [png writeToFile:file atomically:YES];
}

- (int64_t)healthShown {
    int64_t health = -1;
    LFE(view_get_int(_page, "health", &health));
    return health;
}

- (void)checkHud:(NSString *)pages capture:(NSString *)capture {
    if (![self expect:lfe.view_wait(_page, LFE_WAIT_LOADED, 60000) == LFE_OK that:@"hud.fletx is built and loaded"]) {
        [self listen];
        return;
    }
    [self settle];
    [self expect:self.healthShown == 40 && [self colourAtX:20 y:49 is:0x2dd4bf] that:@"the game's health, and its colour on the bar"];
    [self checkDrawing];
    [self expect:_picture.width == HUD_WIDTH && _picture.height == HUD_HEIGHT that:@"a picture of the size asked for"];

    [self clickX:40 y:80];
    [self expect:game.health == 60 && game.bag[0].count == 2 that:@"a click on the first slot uses a potion"];
    [self expect:self.healthShown == 60 that:@"the page shows it"];
    [self expect:_cursor == NSCursor.pointingHandCursor that:@"the pointer has another look over a slot"];
    const float before = game.life;
    for (int i = 0; i < 60; i++) game_frame(1 / 60.0f);
    [self expect:game.life > before + 0.1f that:@"and the scene follows"];

    float turned = _turn.y;
    [self act:NSEventTypeLeftMouseDown x:100 y:20];
    [self act:NSEventTypeLeftMouseDragged x:500 y:300];
    [self act:NSEventTypeLeftMouseUp x:500 y:300];
    [self expect:_turn.y == turned && !_held that:@"a press on the page keeps the pointer: the gem is not dragged"];
    /* Beside the page, then inside its rectangle, below its panel, where it has nothing. */
    for (const NSPoint at : {NSMakePoint(500, 130), NSMakePoint(100, 280)}) {
        turned = _turn.y;
        [self act:NSEventTypeMouseMoved x:at.x y:at.y];
        [self act:NSEventTypeLeftMouseDown x:at.x y:at.y];
        [self expect:_elsewhere && !_held && !_hovered && !_keyboard
                that:at.x == 500 ? @"a press beside the page is the scene's" : @"a press through the page is the scene's"];
        [self act:NSEventTypeLeftMouseDragged x:40 y:80];
        [self act:NSEventTypeLeftMouseUp x:40 y:80];
        [self settle];
        [self expect:_turn.y != turned && game.bag[0].count == 2 that:@"the gem is dragged, over a slot too, which hears nothing of it"];
    }

    /* The third slot, until there is none: the health is low, and the bar takes hud.moss's colour for it. */
    [self clickX:40 y:156];
    [self clickX:40 y:156];
    char items[512];
    LFE(view_get(_page, "items", items, sizeof items, nullptr));
    [self expect:game.health == 5 && self.healthShown == 5 && !strstr(items, "Poison") that:@"the last poison goes from the list"];
    [self expect:[self colourAtX:20 y:49 is:0xf5a524] that:@"a low health has the page's own colour"];

    /* A saved file. */
    NSString *file = [pages stringByAppendingPathComponent:@"hud.moss"];
    NSString *styles = [NSString stringWithContentsOfFile:file encoding:NSUTF8StringEncoding error:nil];
    NSString *changed = [styles stringByReplacingOccurrencesOfString:@"#f5a524" withString:@"#ff00ff"];
    [self expect:styles && ![changed isEqual:styles] && [changed writeToFile:file atomically:NO encoding:NSUTF8StringEncoding error:nil]
            that:@"hud.moss is changed"];
    [self expect:[self barBecomes:0xff00ff] && self.healthShown == 5 that:@"a saved style shows at once, with the game's values"];
    [styles writeToFile:file atomically:NO encoding:NSUTF8StringEncoding error:nil];
    [self expect:[self barBecomes:0xf5a524] that:@"and again"];
    [self clickX:40 y:118];
    [self expect:game.health == 65 && [self colourAtX:20 y:49 is:0x2dd4bf] that:@"and with the game's colour"];
    [self timeCalls];

    game.bag[0].count = 3;
    game.bag[1].count = 1;
    game.bag[2].count = 2;
    game_show(_page);
    [self screenOf:NSMakeSize(960, 600) scale:2];
    [self settle];
    for (int i = 0; i < 75; i++) game_frame(1 / 60.0f);
    _turn = simd_make_float2(0.15f, 0.35f);
    game.wave = 0.45f;
    const std::vector<uint8_t> frame = [self checkDrawing];
    [self expect:_picture.width == 2 * HUD_WIDTH && _picture.height == 2 * HUD_HEIGHT that:@"scale 2: a picture twice as large"];
    if (capture) [self expect:[self save:frame to:capture] that:capture];
    [self timeCalls];
}

- (BOOL)nameIs:(const char *)wanted {
    char name[64] = "";
    [self settle];
    LFE(view_get_text(_page, "name", name, sizeof name, nullptr));
    return strcmp(name, wanted) == 0;
}

- (void)key:(NSString *)characters code:(unsigned short)code {
    for (NSEventType type : {NSEventTypeKeyDown, NSEventTypeKeyUp}) {
        NSEvent *e = [NSEvent keyEventWithType:type location:NSZeroPoint modifierFlags:0 timestamp:0
                                  windowNumber:self.window.windowNumber context:nil characters:characters
                   charactersIgnoringModifiers:characters isARepeat:NO keyCode:code];
        if (type == NSEventTypeKeyDown) [self keyDown:e];
        else [self keyUp:e];
    }
}

/* The keys and the text need a field: the settings of menu.html, in the same view. */
- (void)checkMenu:(NSString *)pages {
    [self screenOf:NSMakeSize(960, 600) scale:1];
    LFE(view_open(_page, [pages stringByAppendingPathComponent:@"menu.html"].fileSystemRepresentation));
    [self settle];
    [self checkDrawing];
    int64_t volume = 0;
    [self clickX:260 y:118];
    LFE(view_get_int(_page, "volume", &volume));
    [self expect:volume == 60 that:@"a page in HTML is there, and used"];

    [self clickX:188 y:73];
    [self expect:_keyboard && _caret.size.height > 0 that:@"a field is being typed in"];
    const NSRange none = NSMakeRange(NSNotFound, 0);
    [self insertText:@"Zoé" replacementRange:none];
    [self expect:[self nameIs:"Zoé"] that:@"text without a key"];
    [self key:@"\x7f" code:51];
    [self expect:[self nameIs:"Zo"] that:@"a key that types nothing"];
    [self setMarkedText:@"にほ" selectedRange:NSMakeRange(1, 1) replacementRange:none];
    [self insertText:@"日本" replacementRange:none];
    [self expect:[self nameIs:"Zo日本"] that:@"text composed by an input method"];
    [self act:NSEventTypeLeftMouseDown x:500 y:300];
    [self act:NSEventTypeLeftMouseUp x:500 y:300];
    [self expect:!_keyboard that:@"a press on the scene takes the keyboard back"];

    /* The page higher than its view: only a turn of the wheel towards its end changes what it shows. */
    LFE(view_resize(_page, HUD_WIDTH, 100, 1));
    [self settle];
    [self drawn:YES];
    [self expect:_picture.height == 100 that:@"another size, another picture"];
    const uint64_t before = _picture.number;
    CGEventRef turn = CGEventCreateScrollWheelEvent(nullptr, kCGScrollEventUnitPixel, 1, -40);
    /* (An event without a window has its place on the first screen, from the bottom for AppKit, from the top for CGEvent.) */
    const NSPoint at = [self convertPoint:NSMakePoint(_pageLeft + 100, _pageTop + 50) toView:nil];
    CGEventSetLocation(turn, CGPointMake(at.x, NSMaxY(NSScreen.screens.firstObject.frame) - at.y));
    [self scrollWheel:[NSEvent eventWithCGEvent:turn]];
    CFRelease(turn);
    [self settle];
    [self drawn:YES];
    [self expect:_picture.number > before that:@"the wheel scrolls the page"];
}

/* A page of the web in the hud's place, as --page opens one: this program's own server has it. Then a page of the program's in
 * the same view. */
- (void)checkSite:(NSString *)pages capture:(NSString *)capture {
    NSString *address = @(site_open());
    lfe_machine machine = {};
    machine.size = sizeof machine;
    LFE(machine_info(&machine));
    if (![self openPage:address in:pages]) {
        char why[1024];
        lfe.last_error(why, sizeof why, nullptr);
        [self expect:!machine.web that:@"only a library without pages of the web refuses one"];
        printf("        a page of the web: not checked, %s\n", why);
        [self end];
        return;
    }
    [self screenOf:NSMakeSize(960, 600) scale:1];
    [self expect:lfe.view_wait(_page, LFE_WAIT_LOADED, 60000) == LFE_OK && machine.web that:@"a page of the web is there"];
    [self settle];
    [self expect:[self.window.title isEqual:[@"http" stringByAppendingString:[address substringFromIndex:4]]]
            that:@"the window has its address"];
    [self expect:[self colourAtX:300 y:300 is:0xc80000] that:@"its colour"];
    const std::vector<uint8_t> frame = [self checkDrawing];
    if (capture) {
        NSString *file = [capture.stringByDeletingPathExtension stringByAppendingString:@"-site.png"];
        [self expect:[self save:frame to:file] that:file];
    }
    [self clickX:300 y:300];
    [self expect:[self colourAtX:300 y:300 is:0x00c800] that:@"it answers a click"];
    for (int i = 0; i < 1000 && !site_was_asked("/clicked"); i++) usleep(10000);
    [self expect:site_was_asked("/clicked") && !site_was_asked("/given") that:@"nothing of the program's is there for it"];

    int64_t volume = 0;
    LFE(view_open(_page, [pages stringByAppendingPathComponent:@"menu.html"].fileSystemRepresentation));
    [self settle];
    LFE(view_get_int(_page, "volume", &volume));
    [self expect:volume == 50 && ![self colourAtX:300 y:300 is:0x00c800] that:@"a page of the program's after it"];
    [self expect:[self.window.title isEqual:TITLE] that:@"and the window has its own title again"];
    LFE(view_open(_page, "http://127.0.0.1:1/"));
    [self expect:lfe.view_wait(_page, LFE_WAIT_LOADED, 60000) == LFE_LOAD_FAILED that:@"an address that cannot be shown is told"];
    [self listen];
    [self end];
}

- (int)check:(NSString *)pages capture:(NSString *)capture {
    [self screenOf:NSMakeSize(960, 600) scale:1];
    if (getenv("NO_FROG")) printf("        hud.fletx: not checked, no frog here ($LILYFRAME_FROG, or on the PATH)\n");
    else [self checkHud:pages capture:capture];
    [self checkMenu:pages];

    LFE(view_load_folder(_page, "/no/such/folder", "index.html"));
    [self expect:lfe.view_wait(_page, LFE_WAIT_LOADED, 20000) == LFE_LOAD_FAILED that:@"a folder that does not exist is told"];
    [self listen];
    const lfe_view gone = _page;
    [self end];
    [self expect:lfe.view_destroy(gone) == LFE_INVALID_VIEW that:@"to destroy a view again is an error"];
    [self expect:lfe.view_focus(gone, 1) == LFE_INVALID_VIEW that:@"and so is any call after"];
    [self drawn:YES];
    [self checkSite:pages capture:capture];
    printf("%d failed\n", failures);
    return failures != 0;
}

@end
