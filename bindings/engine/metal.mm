/*
 * The game of gl.c on a Mac, with AppKit and Metal alone, and the other way to run a page: LFE_VIEW_THREADED. The page lives on
 * a thread of the library's, at its own pace. The engine's frame never waits for it: it takes the last whole picture as a Metal
 * texture (lfe_view_acquire: nothing is copied for the graphics card) and gives it back once the card has finished reading it,
 * in the command buffer's completed handler. To read first: `openPage`, then `drawIn` and `frame`.
 *
 *     metal                              the window: click a slot, drag the gem
 *     metal --check [--capture a.png]    no window: scripted events, the drawing checked; answers 0 or 1
 *     metal --page https://example.com   a page of the web in the hud's place, or any page by its absolute path
 *     metal --pages <folder>             where hud.fletx is; else ../../examples from the program
 *     metal --library <file>             the lilyframe_embed library, when it is not where lilyframe_load.h looks
 *
 * macOS 14 and later:
 *     clang++ -std=c++20 -fobjc-arc -O2 metal.mm -I<folder of lilyframe_embed.h>
 *             -framework AppKit -framework Metal -framework QuartzCore -o build/metal
 */
#import <AppKit/AppKit.h>
#import <Metal/Metal.h>
#import <QuartzCore/QuartzCore.h>
#include <simd/simd.h>

#include <string>
#include <vector>

#include "lilyframe_load.h"

#include "appkit_page.h"
#include "game.h"
#include "scene.h"

/* Both drawings fill the viewport they are given. */
static const char SHADERS[] = R"(
#include <metal_stdlib>
using namespace metal;
#define vec2 float2
#define vec3 float3
#define mat3 float3x3
#define OUT(type, name) thread type &name

struct Corner { float4 position [[position]]; float2 at; };

vertex Corner corner(uint id [[vertex_id]]) {
    float2 corner = float2(id & 1, id >> 1);
    return {float4(corner * 2 - 1, 0, 1), float2(corner.x, 1 - corner.y)};
}

fragment float4 page(Corner in [[stage_in]], texture2d<float> picture [[texture(0)]]) {
    return picture.sample(sampler(filter::nearest), in.at);
}

)" SCENE R"(
struct Seen { float2 screen, turn; float3 game; };

fragment float4 gem_scene(Corner in [[stage_in]], constant Seen &seen [[buffer(0)]]) {
    return float4(scene(in.at, seen.screen, seen.turn, seen.game), 1);
}
)";

struct Seen {
    simd_float2 screen, turn;
    simd_float3 game;
};

static const uint32_t HUD_WIDTH = 292, HUD_HEIGHT = 300, OTHER_WIDTH = 640, OTHER_HEIGHT = 520; /* points, which are CSS pixels */
static const CGFloat HUD_MARGIN = 24;
static NSString *const TITLE = @"A page in Froglet over a Metal scene";
/* How many frames the graphics card may be behind. Each holds a picture of the page: the library lends four at most. */
static const int FRAMES = 2;

/* The engine's one view: its window's content, the scene, the page over it. */
@interface Stage : PageView
@end

@implementation Stage {
    id<MTLDevice> _device;
    id<MTLCommandQueue> _queue;
    id<MTLRenderPipelineState> _scenePipeline, _pagePipeline;
    dispatch_semaphore_t _free; /* the frames that may still be given to the graphics card */
    CAMetalLayer *_surface;
    CADisplayLink *_link;

    CGFloat _scale, _checkScale; /* pixels a point; the check's own */
    simd_float2 _turn;           /* the gem's angles */
    NSPoint _last;               /* where the pointer was */

    uint32_t _width, _height; /* the page's, in points */
    lfe_frame _picture; /* of the page, the one last drawn: its size and its number */
    std::string _text;  /* room for the events' texts */
    int _mistakes;      /* those told since a page came, or did not */
}

/* ---- The page. ---- */

/* The page's `extern "app" fun use(item: String);`. It is called on the page's thread: the game is changed on its own. */
static void use(void *context, const char *, const char *arguments, uint32_t, lfe_reply *) {
    Stage *stage = (__bridge Stage *)context;
    game_item *item = game_named(arguments);
    dispatch_async(dispatch_get_main_queue(), ^{ game_use(stage->_page, item); });
}

/* A MOSS token of the page's: its bar takes the colour of the scene's gem. */
- (void)paintPage { LFE(view_style(_page, "color.accent", "#2dd4bf")); }

/* other: a page's absolute path or an address, opened in the hud's place by the same call. The game gives it nothing. nil: the hud. */
- (BOOL)openPage:(NSString *)other in:(NSString *)pages {
    lfe_view_options options = {};
    options.size = sizeof options;
    /* WATCH is for development: the page changes when hud.fletx or hud.moss is saved. A game that ships leaves it out. */
    options.flags = LFE_VIEW_THREADED | LFE_VIEW_WATCH | (other ? 0 : LFE_VIEW_TRANSPARENT);
    options.width = _width = other ? OTHER_WIDTH : HUD_WIDTH;
    options.height = _height = other ? OTHER_HEIGHT : HUD_HEIGHT;
    options.color_scheme = self.dark ? LFE_SCHEME_DARK : LFE_SCHEME_LIGHT;
    const char *path = other ? other.UTF8String : [pages stringByAppendingPathComponent:@"hud.fletx"].fileSystemRepresentation;
    if (!LFE(view_create(LFE_ABI_VERSION, &options, &_page)) || !LFE(view_open(_page, path))) return NO;
    LFE(view_focus(_page, 0));
    _pageLeft = _pageTop = HUD_MARGIN;
    [self resized];
    if (other) return YES;
    LFE(view_define(_page, "use", use, (__bridge void *)self));
    LFE(view_define(_page, "price", game_price, nullptr));
    [self paintPage];
    game_show(_page);
    return YES;
}

- (void)listen {
    lfe_event e = {};
    e.size = sizeof e;
    /* (The page's thread may say more meanwhile: the rest waits for the next frame.) */
    for (int taken = 0; _page && taken < 256; taken++) {
        const uint32_t status = lfe.view_poll(_page, &e, _text.data(), (uint32_t)_text.size());
        if (status == LFE_BUFFER_TOO_SMALL) {
            /* Longer than any before: the event stays, and is asked for again with room for it. */
            _text.resize((size_t)e.text_length + 1);
            continue;
        }
        if (status == LFE_NOTHING || !lfe_good(status, "view_poll")) return;
        const char *text = _text.c_str();
        if ([self pageSaid:e text:text]) continue;
        switch (e.kind) {
        case LFE_EVENT_LOADED:
            _mistakes = 0;
            break;
        case LFE_EVENT_DIAGNOSTIC:
            lfe_mistake(text);
            _mistakes += e.value == 2;
            break;
        case LFE_EVENT_LOAD_FAILED:
            /* Of a build that failed, the mistakes say it all. */
            if (!_mistakes) fprintf(stderr, "the page did not load: %s\n", text);
            _mistakes = 0;
            break;
        case LFE_EVENT_ADDRESS:
            /* Whose page of the web it is: the player is told, whatever the page says of itself. Empty: one of the game's. */
            self.window.title = e.text_length ? @(text) : TITLE;
            break;
        case LFE_EVENT_CONSOLE:
            if (e.value == 2) fprintf(stderr, "the page's console: %s\n", text);
            break;
        case LFE_EVENT_DEAD:
            /* The game goes on without its page. */
            fprintf(stderr, "the page has ended: %s\n", text);
            LFE(view_destroy(_page));
            [self forgetPage];
            break;
        }
    }
}

/* ---- The drawing. ---- */

- (BOOL)makeDrawing:(id<MTLDevice>)device {
    _device = device;
    _queue = [device newCommandQueue];
    _free = dispatch_semaphore_create(FRAMES);
    _text.resize(4096);
    _turn.x = 0.15f;

    NSError *why = nil;
    id<MTLLibrary> shaders = [device newLibraryWithSource:@(SHADERS) options:nil error:&why];
    MTLRenderPipelineDescriptor *made = [MTLRenderPipelineDescriptor new];
    made.colorAttachments[0].pixelFormat = MTLPixelFormatBGRA8Unorm;
    made.vertexFunction = [shaders newFunctionWithName:@"corner"];
    made.fragmentFunction = [shaders newFunctionWithName:@"gem_scene"];
    if (shaders) _scenePipeline = [device newRenderPipelineStateWithDescriptor:made error:&why];
    /* The page's colours are premultiplied: page + scene * (1 - page's alpha). */
    made.fragmentFunction = [shaders newFunctionWithName:@"page"];
    made.colorAttachments[0].blendingEnabled = YES;
    made.colorAttachments[0].destinationRGBBlendFactor = MTLBlendFactorOneMinusSourceAlpha;
    made.colorAttachments[0].destinationAlphaBlendFactor = MTLBlendFactorOneMinusSourceAlpha;
    if (shaders) _pagePipeline = [device newRenderPipelineStateWithDescriptor:made error:&why];
    if (_scenePipeline && _pagePipeline) return YES;
    fprintf(stderr, "the shaders were refused: %s\n", why.localizedDescription.UTF8String);
    return NO;
}

- (CALayer *)makeBackingLayer {
    _surface = [CAMetalLayer layer];
    _surface.pixelFormat = MTLPixelFormatBGRA8Unorm;
    _surface.maximumDrawableCount = FRAMES + 1;
    /* The page's colours are sRGB's. */
    CGColorSpaceRef colors = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    _surface.colorspace = colors;
    CGColorSpaceRelease(colors);
    return _surface;
}

- (NSSize)pixels { return NSMakeSize(round(self.bounds.size.width * _scale), round(self.bounds.size.height * _scale)); }

- (void)resized {
    _scale = _checkScale ?: self.window.backingScaleFactor;
    const NSSize pixels = self.pixels;
    if (pixels.width < 1 || pixels.height < 1) return;
    _surface.device = _device;
    _surface.contentsScale = _scale;
    _surface.drawableSize = pixels;
    if (_page) LFE(view_resize(_page, _width, _height, (float)_scale));
}

- (void)setFrameSize:(NSSize)size {
    [super setFrameSize:size];
    [self resized];
}

- (void)viewDidChangeBackingProperties { [self resized]; }

/* The scene, and the page over it, in commands ready to be committed. */
- (id<MTLCommandBuffer>)drawIn:(id<MTLTexture>)target page:(BOOL)withPage {
    dispatch_semaphore_wait(_free, DISPATCH_TIME_FOREVER);
    lfe_frame picture = {};
    picture.size = sizeof picture;
    picture.kind = LFE_SURFACE_METAL_TEXTURE;
    picture.device = (__bridge void *)_device;
    /* (`since` stays 0: the last picture, also when it is the one drawn already. LFE_NOTHING: there is none yet.) */
    if (withPage && _page && lfe.view_acquire(_page, &picture) == LFE_OK) _picture = picture;

    MTLRenderPassDescriptor *pass = [MTLRenderPassDescriptor renderPassDescriptor];
    pass.colorAttachments[0].texture = target;
    pass.colorAttachments[0].loadAction = MTLLoadActionDontCare;
    id<MTLCommandBuffer> commands = [_queue commandBuffer];
    id<MTLRenderCommandEncoder> drawing = [commands renderCommandEncoderWithDescriptor:pass];
    const Seen seen = {{(float)target.width, (float)target.height}, _turn, {game.life, game.wave, game.time}};
    [drawing setRenderPipelineState:_scenePipeline];
    [drawing setFragmentBytes:&seen length:sizeof seen atIndex:0];
    [drawing drawPrimitives:MTLPrimitiveTypeTriangleStrip vertexStart:0 vertexCount:4];
    if (picture.token) {
        /* A pixel of the picture is a pixel of the screen. */
        const double left = round(_pageLeft * _scale), top = round(_pageTop * _scale);
        [drawing setViewport:{left, top, (double)picture.width, (double)picture.height, 0, 1}];
        [drawing setRenderPipelineState:_pagePipeline];
        [drawing setFragmentTexture:(__bridge id<MTLTexture>)picture.surface atIndex:0];
        [drawing drawPrimitives:MTLPrimitiveTypeTriangleStrip vertexStart:0 vertexCount:4];
    }
    [drawing endEncoding];

    dispatch_semaphore_t free = _free;
    const uint64_t token = picture.token;
    [commands addCompletedHandler:^(id<MTLCommandBuffer>) {
        if (token) lfe.view_release(token);
        dispatch_semaphore_signal(free);
    }];
    return commands;
}

/* ---- The engine. ---- */

/* One frame: the game, what the page said, the drawing. The page's own turns are on its thread. */
- (void)frame:(CADisplayLink *)link {
    const float seconds = (float)(link.targetTimestamp - link.timestamp);
    game_frame(seconds);
    if (!_elsewhere) _turn.y += seconds * 0.5f;
    [self listen];
    id<CAMetalDrawable> drawable = [_surface nextDrawable];
    if (!drawable) return;
    id<MTLCommandBuffer> commands = [self drawIn:drawable.texture page:YES];
    [commands presentDrawable:drawable];
    [commands commit];
}

/* The pointer beside the page, or through it, drags the gem. */
- (void)scenePointer:(uint32_t)kind at:(NSPoint)p {
    if (_elsewhere && kind == LFE_POINTER_MOVE) _turn += simd_make_float2((float)(p.y - _last.y), (float)(p.x - _last.x)) * 0.01f;
    _last = p;
}

- (void)start {
    _link = [self displayLinkWithTarget:self selector:@selector(frame:)];
    [_link addToRunLoop:NSRunLoop.mainRunLoop forMode:NSRunLoopCommonModes];
}

- (void)end {
    [_link invalidate];
    if (_page) LFE(view_destroy(_page));
    [self forgetPage];
    /* What the graphics card still reads is given back before the program goes. */
    for (int i = 0; i < FRAMES; i++) dispatch_semaphore_wait(_free, DISPATCH_TIME_FOREVER);
    for (int i = 0; i < FRAMES; i++) dispatch_semaphore_signal(_free);
}

@end

#include "metal_check.h"

/* ---- The program. ---- */

int main(int argc, const char **argv) {
    @autoreleasepool {
        bool checking = false;
        const char *library = nullptr;
        NSString *capture = nil, *other = nil, *folder = NSBundle.mainBundle.executablePath.stringByDeletingLastPathComponent;
        NSString *pages = [folder stringByAppendingPathComponent:@"../../examples"];
        for (int i = 1; i < argc; i++) {
            const std::string word = argv[i];
            if (word == "--check") checking = true;
            else if (word == "--capture" && i + 1 < argc) capture = @(argv[++i]);
            else if (word == "--page" && i + 1 < argc) other = @(argv[++i]);
            else if (word == "--pages" && i + 1 < argc) pages = @(argv[++i]);
            else if (word == "--library" && i + 1 < argc) library = argv[++i];
        }
        [NSApplication sharedApplication];
        char why[4 * 4096 + 256];
        if (!lfe_load(library, folder.fileSystemRepresentation, why, sizeof why)) {
            fprintf(stderr, "%s\n", why);
            return 1;
        }
        id<MTLDevice> device = MTLCreateSystemDefaultDevice();
        if (!device) {
            fprintf(stderr, "this Mac has no Metal device\n");
            return 1;
        }
        const NSRect place = NSMakeRect(0, 0, 960, 600);
        const NSWindowStyleMask style =
            NSWindowStyleMaskTitled | NSWindowStyleMaskClosable | NSWindowStyleMaskMiniaturizable | NSWindowStyleMaskResizable;
        NSWindow *window = [[NSWindow alloc] initWithContentRect:place styleMask:style backing:NSBackingStoreBuffered defer:YES];
        window.releasedWhenClosed = NO;
        window.title = TITLE;
        Stage *stage = [[Stage alloc] initWithFrame:place];
        stage.wantsLayer = YES;
        window.contentView = stage;
        if (![stage makeDrawing:device] || ![stage openPage:other in:pages]) return 1;
        if (checking) return [stage check:pages capture:capture];

        /* A held key repeats, as in a game, in place of the menu of its accents. */
        [NSUserDefaults.standardUserDefaults registerDefaults:@{@"ApplePressAndHoldEnabled" : @NO}];
        NSApp.activationPolicy = NSApplicationActivationPolicyRegular;
        NSMenu *bar = [NSMenu new], *menu = [NSMenu new];
        [menu addItemWithTitle:@"Quit" action:@selector(performClose:) keyEquivalent:@"q"];
        [bar addItemWithTitle:@"" action:nil keyEquivalent:@""].submenu = menu;
        NSApp.mainMenu = bar;
        [NSNotificationCenter.defaultCenter addObserverForName:NSWindowWillCloseNotification object:window queue:nil
                                                    usingBlock:^(NSNotification *) { [NSApp stop:nil]; }];
        [window center];
        [window makeKeyAndOrderFront:nil];
        [stage start];
        [NSApp activate];
        [NSApp run];
        [stage end];
    }
    return 0;
}
