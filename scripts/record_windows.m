// One ScreenCaptureKit stream. The only eligible surfaces are our two exact
// WindowServer IDs and the live process monitor owned by this recorder.
#import <Cocoa/Cocoa.h>
#import <ScreenCaptureKit/ScreenCaptureKit.h>
#import <AVFoundation/AVFoundation.h>

static NSString *folder;
static int owner, number;
static SCDisplay *display;
static SCWindow *studio, *meter;
static SCStream *stream;
static SCRecordingOutput *file;
static NSPanel *panel;
static NSTextField *action, *processes, *listener;
static BOOL adding, stopping;

static NSString *path(NSString *name) {
    return [folder stringByAppendingPathComponent:name];
}
static void fail(NSString *why) {
    fprintf(stderr, "%s\n", why.UTF8String);
    exit(1);
}
static void check(NSError *error) {
    if (error) fail(error.description);
}
static void marker(NSString *name) {
    [@"ok" writeToFile:path(name) atomically:YES encoding:NSUTF8StringEncoding error:nil];
}
static SCWindow *owned(SCShareableContent *content, pid_t pid, CGWindowID wid) {
    for (SCWindow *w in content.windows) {
        if (w.windowID == wid && w.owningApplication.processID == pid &&
            w.windowLayer < CGWindowLevelForKey(kCGDesktopWindowLevelKey) && w.onScreen) return w;
    }
    return nil;
}
static void query(void (^callback)(SCShareableContent *)) {
    [SCShareableContent getShareableContentExcludingDesktopWindows:NO onScreenWindowsOnly:NO
        completionHandler:^(SCShareableContent *content, NSError *error) {
            check(error);
            dispatch_async(dispatch_get_main_queue(), ^{ callback(content); });
        }];
}
static NSTextField *label(NSString *text, NSRect frame, CGFloat size, BOOL mono) {
    NSTextField *item = [NSTextField labelWithString:text];
    item.font = mono ? [NSFont monospacedSystemFontOfSize:size weight:NSFontWeightMedium] :
                       [NSFont systemFontOfSize:size weight:NSFontWeightSemibold];
    item.textColor = NSColor.whiteColor;
    item.frame = frame;
    [panel.contentView addSubview:item];
    return item;
}
static NSColor *color(int r, int g, int b) {
    return [NSColor colorWithSRGBRed:r/255. green:g/255. blue:b/255. alpha:1];
}
static void makePanel(CGRect frame) {
    CGFloat top = NSMaxY(NSScreen.screens.firstObject.frame);
    NSRect rect = NSMakeRect(frame.origin.x, top - CGRectGetMaxY(frame) - 102,
                             frame.size.width, 88);
    panel = [[NSPanel alloc] initWithContentRect:rect
        styleMask:NSWindowStyleMaskBorderless | NSWindowStyleMaskNonactivatingPanel
        backing:NSBackingStoreBuffered defer:NO];
    panel.hidesOnDeactivate = NO;
    panel.ignoresMouseEvents = YES;
    panel.level = CGWindowLevelForKey(kCGDesktopWindowLevelKey) - 1;
    panel.opaque = NO;
    panel.hasShadow = NO;
    panel.backgroundColor = NSColor.clearColor;
    panel.contentView.wantsLayer = YES;
    panel.contentView.layer.backgroundColor = color(16,27,45).CGColor;
    panel.contentView.layer.cornerRadius = 13;
    label(@"STUDIO  /  ACTION", NSMakeRect(24,48,330,20), 14, YES).textColor = color(144,176,220);
    label(@"ps  /  MANAGED PROCESSES", NSMakeRect(387,48,325,20), 14, YES).textColor = color(144,176,220);
    label(@"lsof  /  TCP LISTEN", NSMakeRect(756,48,303,20), 14, YES).textColor = color(144,176,220);
    action = label(@"", NSMakeRect(23,15,355,30), 22, NO);
    processes = label(@"", NSMakeRect(386,15,362,30), 20, YES);
    listener = label(@"", NSMakeRect(755,15,336,30), 20, YES);
    [panel orderFront:nil];
    [panel display];
    [CATransaction flush];
}
static SCContentFilter *filter(SCWindow *guest) {
    SCContentFilter *f = [[SCContentFilter alloc] initWithDisplay:display
         includingWindows:guest ? @[studio, meter, guest] : @[studio, meter]];
    f.includeMenuBar = NO;
    return f;
}
static void tick(void) {
    NSData *bytes = [NSData dataWithContentsOfFile:path(@"monitor.json")];
    if (!bytes || stopping) return;
    NSDictionary *row = [NSJSONSerialization JSONObjectWithData:bytes options:0 error:nil];
    if (!row) return;
    action.stringValue = row[@"action"];
    processes.stringValue = row[@"processes"];
    listener.stringValue = row[@"listener"];
    processes.textColor = listener.textColor = [row[@"verified"] boolValue] ?
        color(116,236,199) : NSColor.whiteColor;
    [panel displayIfNeeded];
    [CATransaction flush];
    if (!adding && row[@"guest"]) {
        adding = YES;
        int pid = [row[@"guest"][0] intValue], wid = [row[@"guest"][1] intValue];
        query(^(SCShareableContent *content) {
            SCWindow *guest = owned(content, pid, wid);
            if (!guest) { adding = NO; return; }
            if (!CGRectContainsRect(studio.frame, guest.frame)) fail(@"Guest outside capture area");
            fprintf(stderr,"Including guest %d #%d\n",pid,wid);
            [stream updateContentFilter:filter(guest) completionHandler:^(NSError *error) {
                check(error);
                dispatch_async(dispatch_get_main_queue(), ^{ marker(@"guest-added"); });
            }];
        });
    }
    if ([row[@"finish"] boolValue]) {
        stopping = YES;
        [stream stopCaptureWithCompletionHandler:^(NSError *error){ check(error); }];
    }
}

@interface Recorder : NSObject <SCRecordingOutputDelegate, SCStreamDelegate>
@end
@implementation Recorder
- (void)recordingOutputDidStartRecording:(SCRecordingOutput *)output {
    marker(@"recording");
}
- (void)recordingOutputDidFinishRecording:(SCRecordingOutput *)output {
    fprintf(stderr,"Captured %.3f s, %ld bytes\n", CMTimeGetSeconds(output.recordedDuration),
            (long)output.recordedFileSize);
    if (!stopping) fail(@"Recording ended early");
    marker(@"finished");
    exit(0);
}
- (void)recordingOutput:(SCRecordingOutput *)output didFailWithError:(NSError *)error { check(error); }
- (void)stream:(SCStream *)source didStopWithError:(NSError *)error { check(error); }
@end

static Recorder *delegate;
static void start(void) {
    query(^(SCShareableContent *content) {
        studio = owned(content, owner, number);
        if (!studio) fail(@"Missing background Studio window");
        CGRect box = studio.frame;
        if (box.size.width < 1099) fail(@"Studio needs a wider display");
        makePanel(box);
        CGRect crop = CGRectMake(box.origin.x-16, box.origin.y-16,
                                 box.size.width+32, box.size.height+134);
        for (SCDisplay *d in content.displays) {
            if (CGRectContainsRect(d.frame, crop)) { display = d; break; }
        }
        if (!display) fail(@"Studio and monitor must fit on one display");
        fprintf(stderr, "Studio %d #%d %s\n",owner,number, NSStringFromRect(box).UTF8String);
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 180*NSEC_PER_MSEC), dispatch_get_main_queue(), ^{
            query(^(SCShareableContent *updated) {
                meter = owned(updated, getpid(), (int)panel.windowNumber);
                if (!meter) fail(@"Missing monitor");
                fprintf(stderr,"Monitor %d #%ld, %s\n", getpid(), (long)panel.windowNumber,
                        NSStringFromRect(meter.frame).UTF8String);
                SCStreamConfiguration *c = [SCStreamConfiguration new];
                c.showsCursor = NO;
                c.capturesAudio = NO;
                c.captureMicrophone = NO;
                c.includeChildWindows = NO;
                c.sourceRect = CGRectOffset(crop,-display.frame.origin.x,-display.frame.origin.y);
                c.width = (NSUInteger)crop.size.width;
                c.height = (NSUInteger)crop.size.height;
                c.backgroundColor = color(74,99,131).CGColor;
                c.minimumFrameInterval = CMTimeMake(1,20);
                c.queueDepth = 5;
                SCRecordingOutputConfiguration *out = [SCRecordingOutputConfiguration new];
                out.outputURL = [NSURL fileURLWithPath:path(@"take.mp4")];
                delegate = [Recorder new];
                stream = [[SCStream alloc] initWithFilter:filter(nil) configuration:c delegate:delegate];
                file = [[SCRecordingOutput alloc] initWithConfiguration:out delegate:delegate];
                NSError *error = nil;
                if (![stream addRecordingOutput:file error:&error]) fail(error.description);
                tick();
                [stream startCaptureWithCompletionHandler:^(NSError *error) { check(error); }];
                [NSTimer scheduledTimerWithTimeInterval:0.04 repeats:YES
                         block:^(NSTimer *timer){ (void)timer; tick(); }];
            });
        });
    });
}

int main(int argc, const char **argv) {
    @autoreleasepool {
        if (argc != 4 || !CGPreflightScreenCaptureAccess()) fail(@"Screen recording permission required");
        folder = [NSString stringWithUTF8String:argv[1]];
        owner = atoi(argv[2]);
        number = atoi(argv[3]);
        if (owner <= 0 || number <= 0 || ![folder isAbsolutePath]) fail(@"Invalid arguments");
        [NSApplication.sharedApplication setActivationPolicy:NSApplicationActivationPolicyProhibited];
        start();
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 35*NSEC_PER_SEC), dispatch_get_main_queue(),
                       ^{ fail(@"Recording timed out"); });
        [NSApp run];
    }
    return 0;
}
