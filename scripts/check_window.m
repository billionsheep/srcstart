// Query WindowServer independently and inspect the runner's WebKit screenshot.
#import <Cocoa/Cocoa.h>
#import <CoreGraphics/CoreGraphics.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    @autoreleasepool {
        if (argc != 4) return 2;
        int pid = atoi(argv[1]), number = atoi(argv[2]);
        NSArray *windows = CFBridgingRelease(CGWindowListCopyWindowInfo(
            kCGWindowListOptionOnScreenOnly, kCGNullWindowID));
        BOOL visible = NO;
        for (NSDictionary *window in windows) {
            if ([window[(__bridge NSString *)kCGWindowOwnerPID] intValue] == pid &&
                [window[(__bridge NSString *)kCGWindowNumber] intValue] == number) {
                NSDictionary *bounds = window[(__bridge NSString *)kCGWindowBounds];
                NSInteger layer = [window[(__bridge NSString *)kCGWindowLayer] integerValue];
                if (layer >= CGWindowLevelForKey(kCGDesktopWindowLevelKey) ||
                    NSWorkspace.sharedWorkspace.frontmostApplication.processIdentifier == pid) {
                    fprintf(stderr, "Unsafe layer %ld or foreground=%d\n", (long)layer,
                            NSWorkspace.sharedWorkspace.frontmostApplication.processIdentifier == pid); return 6;
                }
                visible = [window[(__bridge NSString *)kCGWindowIsOnscreen] boolValue] && [bounds[@"Width"] intValue] >= 200 && [bounds[@"Height"] intValue] >= 150;
            }
        }
        if (!visible) { fprintf(stderr, "No visible window %d owned by %d\n",number,pid); return 3; }
        NSBitmapImageRep *bitmap = [NSBitmapImageRep imageRepWithData:
            [NSData dataWithContentsOfFile:[NSString stringWithUTF8String:argv[3]]]];
        if (bitmap.pixelsWide < 200 || bitmap.pixelsHigh < 150) return 4;
        double lo = 1, hi = 0, sum = 0, squares = 0, count = 0;
        for (NSInteger y = 0; y < bitmap.pixelsHigh; y += 5) {
            for (NSInteger x = 0; x < bitmap.pixelsWide; x += 5) {
                NSColor *color = [[bitmap colorAtX:x y:y] colorUsingColorSpace:[NSColorSpace sRGBColorSpace]];
                double value = color.alphaComponent * (color.redComponent*0.3 + color.greenComponent*0.59 + color.blueComponent*0.11);
                lo = MIN(lo,value);
                hi = MAX(hi,value);
                sum += value;
                squares += value*value;
                count++;
            }
        }
        double sigma = sqrt(MAX(0, squares/count - (sum/count)*(sum/count)));
        printf("WindowServer pid %d #%d, %ldx%ld, pixel deviation %.3f\n",
            pid,number,(long)bitmap.pixelsWide,(long)bitmap.pixelsHigh,sigma);
        return hi-lo > 0.18 && sigma > 0.010 ? 0 : 5;
    }
}
