#import <AppKit/AppKit.h>
#import <Carbon/Carbon.h>
#import <InputMethodKit/InputMethodKit.h>

static int registerInputSource(NSBundle *bundle) {
    OSStatus status = TISRegisterInputSource((__bridge CFURLRef)bundle.bundleURL);
    if (status != noErr) {
        fprintf(stderr, "TISRegisterInputSource: %d\n", (int)status);
        return 1;
    }
    NSString *sourceID = [bundle.bundleIdentifier stringByAppendingString:@".Pinyin"];
    NSDictionary *filter = @{(__bridge NSString *)kTISPropertyInputSourceID: sourceID};
    CFArrayRef sources = TISCreateInputSourceList((__bridge CFDictionaryRef)filter, true);
    if (!sources || CFArrayGetCount(sources) != 1) {
        if (sources) { CFRelease(sources); }
        fprintf(stderr, "AxRime input source unavailable: %s\n", sourceID.UTF8String);
        return 1;
    }
    TISInputSourceRef source = (TISInputSourceRef)CFArrayGetValueAtIndex(sources, 0);
    status = TISEnableInputSource(source);
    CFRelease(sources);
    if (status != noErr) {
        fprintf(stderr, "TISEnableInputSource: %d\n", (int)status);
        return 1;
    }
    printf("Enabled %s\n", sourceID.UTF8String);
    return 0;
}

int main(int argc, const char **argv) {
    @autoreleasepool {
        NSBundle *bundle = NSBundle.mainBundle;
        if (argc == 2 && strcmp(argv[1], "--register") == 0) {
            return registerInputSource(bundle);
        }
        NSApplication *app = NSApplication.sharedApplication;
        IMKServer *server = [[IMKServer alloc]
            initWithName:[bundle objectForInfoDictionaryKey:@"InputMethodConnectionName"]
            bundleIdentifier:bundle.bundleIdentifier];
        if (!server) {
            fputs("AxRime: could not start the input method server\n", stderr);
            return 1;
        }
        // ARC must retain the server for the duration of the event loop.
        __attribute__((objc_precise_lifetime)) IMKServer *runningServer = server;
        (void)runningServer;
        [app run];
    }
    return 0;
}
