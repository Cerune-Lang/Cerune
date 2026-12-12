// Run on the hosted macOS runners. No key window, display capture or global input.
#import "../src/appkit.m"
#include <assert.h>
int main(void) {
    @autoreleasepool {
        void *handle = ce_open(320, 350, 0);
        assert(handle);
        NSWindow *window = (__bridge NSWindow *)handle;
        CeruneView *view = (CeruneView *)window.contentView;
        assert(!window.visible);
        [window setContentSize:NSMakeSize(400, 380)];
        uint32_t rgb[4] = {0xff0000, 0x00ff00, 0x0000ff, 0xffffff};
        assert(ce_present(handle, rgb, 2, 2, (const uint8_t *)"Test", 4));
        assert([window.title isEqualToString:@"Test"]);
        memset(rgb, 0, sizeof(rgb));
        CGImageRef image = [view.frameImage CGImageForProposedRect:NULL context:nil hints:nil];
        assert(image && CGImageGetWidth(image) == 2 && CGImageGetHeight(image) == 2);
        NSBitmapImageRep *rep = [[NSBitmapImageRep alloc] initWithCGImage:image];
        NSColor *color = [[rep colorAtX:0 y:0] colorUsingColorSpace:NSColorSpace.sRGBColorSpace];
        assert(color.redComponent > .99 && color.blueComponent < .01);
        NSEvent *mouse = [NSEvent mouseEventWithType:NSEventTypeLeftMouseDown
             location:NSMakePoint(70,278) modifierFlags:0 timestamp:0 windowNumber:window.windowNumber
             context:nil eventNumber:1 clickCount:1 pressure:1];
        [view mouseDown:mouse];
        NSEvent *key = [NSEvent keyEventWithType:NSEventTypeKeyDown location:NSZeroPoint
             modifierFlags:0 timestamp:0 windowNumber:window.windowNumber context:nil
             characters:@"日🌙" charactersIgnoringModifiers:@"日🌙" isARepeat:NO keyCode:0];
        [view keyDown:key];
        CeInput input[256];
        int32_t w, h;
        assert(ce_poll(handle,input,&w,&h) == 3 && w == 400 && h == 380);
        assert(input[0].kind == CeDown && input[0].x == 70 && input[0].y == 102);
        assert(input[1].kind == CeText && input[1].x == 0x65e5);
        assert(input[2].kind == CeText && input[2].x == 0x1f319);
        assert(ce_poll(handle,input,&w,&h) == 0);
        assert(!window.visible);
        [window close];
        assert(ce_poll(handle,input,&w,&h) == -1);
        ce_close(handle);
    }
    return 0;
}
