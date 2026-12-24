#import <AppKit/AppKit.h>
#import <Carbon/Carbon.h>
#import <InputMethodKit/InputMethodKit.h>

static CFArrayRef copySources(NSString *sourceID, bool includeDisabled) {
    NSDictionary *filter = @{(__bridge NSString *)kTISPropertyInputSourceID: sourceID};
    return TISCreateInputSourceList((__bridge CFDictionaryRef)filter, includeDisabled);
}

static bool hasSource(NSString *sourceID, bool includeDisabled) {
    CFArrayRef sources = copySources(sourceID, includeDisabled);
    bool found = sources && CFArrayGetCount(sources) == 1;
    if (sources) {
        CFRelease(sources);
    }
    return found;
}

static bool enableSource(NSString *sourceID) {
    CFArrayRef sources = copySources(sourceID, true);
    if (!sources || CFArrayGetCount(sources) != 1) {
        if (sources) {
            CFRelease(sources);
        }
        fprintf(stderr, "AxRime input source unavailable: %s\n", sourceID.UTF8String);
        return false;
    }
    TISInputSourceRef source = (TISInputSourceRef)CFArrayGetValueAtIndex(sources, 0);
    OSStatus status = TISEnableInputSource(source);
    CFRelease(sources);
    if (status != noErr) {
        fprintf(stderr, "TISEnableInputSource(%s): %d\n", sourceID.UTF8String, (int)status);
        return false;
    }
    return true;
}

static int registerInputSource(NSBundle *bundle, bool enable) {
    OSStatus status = TISRegisterInputSource((__bridge CFURLRef)bundle.bundleURL);
    if (status != noErr) {
        fprintf(stderr, "TISRegisterInputSource: %d\n", (int)status);
        return 1;
    }
    NSString *bundleID = bundle.bundleIdentifier;
    NSDictionary *modes = [bundle objectForInfoDictionaryKey:@"ComponentInputModeDict"];
    NSArray<NSString *> *sourceIDs = modes[@"tsVisibleInputModeOrderedArrayKey"];
    if (!sourceIDs.count || !hasSource(bundleID, true)) {
        fprintf(stderr, "AxRime bundle input source or mode list is unavailable\n");
        return 1;
    }
    for (NSString *sourceID in sourceIDs) {
        if (!hasSource(sourceID, true)) {
            fprintf(stderr, "AxRime input source was not discovered: %s\n", sourceID.UTF8String);
            return 1;
        }
    }
    if (enable && (!enableSource(bundleID) || !hasSource(bundleID, false))) {
        return 1;
    }
    for (NSString *sourceID in sourceIDs) {
        if (enable && (!enableSource(sourceID) || !hasSource(sourceID, false))) {
            fprintf(stderr, "AxRime input source remains disabled: %s\n", sourceID.UTF8String);
            return 1;
        }
        printf("%s %s\n", enable ? "Enabled" : "Registered", sourceID.UTF8String);
    }
    return 0;
}

int main(int argc, const char **argv) {
    @autoreleasepool {
        NSBundle *bundle = NSBundle.mainBundle;
        if (argc == 2 && strcmp(argv[1], "--register") == 0) {
            return registerInputSource(bundle, true);
        }
        if (argc == 2 && strcmp(argv[1], "--register-only") == 0) {
            return registerInputSource(bundle, false);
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
