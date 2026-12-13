// AppKit owns the window and delivers events. Cerune supplies the complete RGB image.
#import <AppKit/AppKit.h>
#include <stdint.h>

typedef struct { int32_t kind, x, y; } CeInput;
enum { CeDown=1, CeDrag, CeUp, CeScroll, CeKey, CeText, CeShortcut, CeBlur, CeLeave };

@interface CeruneView : NSView <NSWindowDelegate> {
    CeInput pending[256];
    size_t count;
}
@property(nonatomic, strong) NSImage *frameImage;
@property(nonatomic) BOOL closed;
@property(nonatomic, strong) NSTrackingArea *tracking;
- (size_t)drain:(CeInput *)target;
@end

@implementation CeruneView
- (BOOL)acceptsFirstResponder { return YES; }
- (void)windowWillClose:(NSNotification *)note {
    (void)note;
    self.closed = YES;
}
- (void)drawRect:(NSRect)rect {
    (void)rect;
    [NSGraphicsContext currentContext].imageInterpolation = NSImageInterpolationNone;
    [self.frameImage drawInRect:self.bounds];
}
- (void)enqueue:(CeInput)input {
    if (input.kind == CeDrag && count && pending[count - 1].kind == CeDrag) {
        pending[count - 1] = input;
    } else if (count < 254 || (input.kind == CeUp && count == 254) || (input.kind == CeBlur && count < 256)) {
        pending[count++] = input;
    }
}
- (void)windowDidResignKey:(NSNotification *)note {
    (void)note;
    [self enqueue:(CeInput){CeBlur,0,0}];
}
- (size_t)drain:(CeInput *)target {
    size_t n = count;
    memcpy(target, pending, count * sizeof(CeInput));
    count = 0;
    return n;
}
- (void)pointer:(NSEvent *)event kind:(int)kind {
    NSPoint p = [self convertPoint:event.locationInWindow fromView:nil];
    [self enqueue:(CeInput){kind, (int32_t)floor(p.x), (int32_t)floor(self.bounds.size.height - p.y)}];
}
- (void)updateTrackingAreas {
    [super updateTrackingAreas];
    if (self.tracking) [self removeTrackingArea:self.tracking];
    self.tracking = [[NSTrackingArea alloc] initWithRect:NSZeroRect
        options:NSTrackingActiveInKeyWindow | NSTrackingInVisibleRect | NSTrackingMouseMoved | NSTrackingMouseEnteredAndExited
        owner:self userInfo:nil];
    [self addTrackingArea:self.tracking];
}
- (void)mouseMoved:(NSEvent *)event { [self pointer:event kind:CeDrag]; }
- (void)mouseExited:(NSEvent *)event { (void)event; [self enqueue:(CeInput){CeLeave,0,0}]; }
- (void)mouseDown:(NSEvent *)event { [self pointer:event kind:CeDown]; }
- (void)mouseDragged:(NSEvent *)event { [self pointer:event kind:CeDrag]; }
- (void)mouseUp:(NSEvent *)event { [self pointer:event kind:CeUp]; }
- (void)scrollWheel:(NSEvent *)event {
    double dy = -event.scrollingDeltaY * (event.hasPreciseScrollingDeltas ? 1 : 40);
    [self enqueue:(CeInput){CeScroll, (int32_t)round(fmax(-8192, fmin(8192, dy))), 0}];
}
- (void)keyDown:(NSEvent *)event {
    if (event.modifierFlags & NSEventModifierFlagControl) return;
    if (event.modifierFlags & NSEventModifierFlagCommand) {
        NSString *key = event.charactersIgnoringModifiers;
        if (key.length == 1) [self enqueue:(CeInput){CeShortcut, [key characterAtIndex:0], 0}];
        return;
    }
    switch (event.keyCode) {
        case 36: case 53: case 48: case 51: case 76: case 115: case 116: case 117:
        case 119: case 121: case 123: case 124: case 125: case 126:
            [self enqueue:(CeInput){CeKey, event.keyCode, !!(event.modifierFlags & NSEventModifierFlagShift)}];
            return;
        default: break;
    }
    NSString *text = event.characters;
    for (NSUInteger i = 0; i < text.length; ++i) {
        uint32_t c = [text characterAtIndex:i];
        if (CFStringIsSurrogateHighCharacter(c) && i + 1 < text.length) {
            unichar next = [text characterAtIndex:i + 1];
            if (CFStringIsSurrogateLowCharacter(next)) {
                c = CFStringGetLongCharacterForSurrogatePair(c, next);
                ++i;
            }
        }
        if (c < 0xf700 || c > 0xf8ff) [self enqueue:(CeInput){CeText, (int32_t)c, 0}];
    }
}
@end

void *ce_open(int width, int height, int visible) {
    @autoreleasepool {
        if (![NSThread isMainThread]) return NULL;
        [NSApplication sharedApplication];
        if (visible) {
            [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
            [NSApp finishLaunching];
        }
        NSRect rect = NSMakeRect(0, 0, width, height);
        NSUInteger style = NSWindowStyleMaskTitled | NSWindowStyleMaskClosable |
                           NSWindowStyleMaskResizable | NSWindowStyleMaskMiniaturizable;
        NSWindow *window = [[NSWindow alloc] initWithContentRect:rect styleMask:style
                                  backing:NSBackingStoreBuffered defer:NO];
        if (!window) return NULL;
        window.releasedWhenClosed = NO;
        window.contentMaxSize = NSMakeSize(8192, 8192);
        CeruneView *view = [[CeruneView alloc] initWithFrame:rect];
        window.contentView = view;
        window.delegate = view;
        [window makeFirstResponder:view];
        if (visible) {
            [window center];
            [window makeKeyAndOrderFront:nil];
        }
        return (__bridge_retained void *)window;
    }
}

int ce_poll(void *handle, CeInput *events, int32_t *width, int32_t *height) {
    @autoreleasepool {
        NSWindow *window = (__bridge NSWindow *)handle;
        CeruneView *view = (CeruneView *)window.contentView;
        for (int i = 0; i < 128 && !view.closed; ++i) {
            NSEvent *event = [NSApp nextEventMatchingMask:NSEventMaskAny untilDate:[NSDate distantPast]
                                      inMode:NSDefaultRunLoopMode dequeue:YES];
            if (!event) break;
            [NSApp sendEvent:event];
        }
        if (view.closed) return -1;
        [NSApp updateWindows];
        *width = (int32_t)view.bounds.size.width;
        *height = (int32_t)view.bounds.size.height;
        return (int)[view drain:events];
    }
}

int ce_present(void *handle, const uint32_t *pixels, int w, int h, const uint8_t *title, size_t len) {
    @autoreleasepool {
        NSWindow *window = (__bridge NSWindow *)handle;
        CeruneView *view = (CeruneView *)window.contentView;
        window.title = [[NSString alloc] initWithBytes:title length:len encoding:NSUTF8StringEncoding];
        // The next Cerune frame may reuse the slice before AppKit calls drawRect.
        NSData *bytes = [NSData dataWithBytes:pixels length:(size_t)w * h * 4];
        CGDataProviderRef provider = CGDataProviderCreateWithCFData((__bridge CFDataRef)bytes);
        if (!provider) return 0;
        CGColorSpaceRef rgb = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        CGImageRef image = CGImageCreate(w, h, 8, 32, w * 4, rgb,
                 kCGBitmapByteOrder32Host | kCGImageAlphaNoneSkipFirst, provider, NULL, false,
                 kCGRenderingIntentDefault);
        CGColorSpaceRelease(rgb);
        CGDataProviderRelease(provider);
        if (!image) return 0;
        view.frameImage = [[NSImage alloc] initWithCGImage:image size:NSMakeSize(w, h)];
        CGImageRelease(image);
        view.needsDisplay = YES;
        return view.frameImage != nil;
    }
}

void ce_close(void *handle) {
    @autoreleasepool {
        NSWindow *window = (__bridge_transfer NSWindow *)handle;
        CeruneView *view = (CeruneView *)window.contentView;
        window.delegate = nil;
        if (!view.closed) [window close];
    }
}
