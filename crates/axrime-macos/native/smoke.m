#import "controller.h"

@interface TestClient : NSObject
@property(nonatomic, copy) NSString *marked;
@property(nonatomic, copy) NSString *committed;
@end

@implementation TestClient
- (void)setMarkedText:(NSString *)text selectionRange:(NSRange)selection replacementRange:(NSRange)replacement {
    (void)replacement;
    NSCAssert(selection.location == text.length, @"caret is at the end of marked text");
    self.marked = text;
}
- (void)insertText:(NSString *)text replacementRange:(NSRange)replacement {
    (void)replacement;
    self.committed = text;
    self.marked = @"";
}
- (NSDictionary *)attributesForCharacterIndex:(NSUInteger)index lineHeightRectangle:(NSRect *)rect {
    (void)index;
    const NSRect screen = NSScreen.mainScreen.visibleFrame;
    *rect = NSMakeRect(NSMidX(screen), NSMidY(screen), 1, 18);
    return @{};
}
@end

static BOOL key(AxrimeClientSession *session, NSString *text, NSEventModifierFlags flags) {
    NSEvent *event = [NSEvent keyEventWithType:NSEventTypeKeyDown location:NSZeroPoint
        modifierFlags:flags timestamp:0 windowNumber:0 context:nil characters:text
        charactersIgnoringModifiers:text isARepeat:NO keyCode:0];
    return [session handleEvent:event];
}

static void type(AxrimeClientSession *session, NSString *text) {
    for (NSUInteger index = 0; index < text.length; index++) {
        NSCAssert(key(session, [text substringWithRange:NSMakeRange(index, 1)], 0),
                  @"the key should be handled");
    }
}

static NSWindow *visibleCandidatePanel(void) {
    for (NSWindow *window in NSApp.windows) {
        if ([NSStringFromClass(window.class) isEqualToString:@"AxrimeCandidatePanel"] && window.isVisible) {
            return window;
        }
    }
    return nil;
}

int main(int argc, const char *argv[]) {
    @autoreleasepool {
        NSCAssert(argc == 2, @"pass the path to the bundled input source icon");
        NSImage *icon = [[NSImage alloc] initWithContentsOfFile:@(argv[1])];
        NSCAssert(NSEqualSizes(icon.size, NSMakeSize(16, 16)),
                  @"the input source icon must fit a standard menu row");
        [NSApplication sharedApplication];
        NSCAssert(NSScreen.mainScreen, @"the test needs a macOS window server");
        AxrimeInputController *controller = [AxrimeInputController alloc];
        NSCAssert([controller.menu itemWithTag:0].action == @selector(showPreferences:),
                  @"the input source menu exposes AxRime settings");
        TestClient *first = [TestClient new];
        TestClient *second = [TestClient new];
        AxrimeClientSession *one = [AxrimeClientSession new];
        AxrimeClientSession *two = [AxrimeClientSession new];

        [one activate:(id<IMKTextInput>)first];
        NSCAssert(!key(one, @"-", 0) && !key(one, @"=", 0),
                  @"pass punctuation through outside composition");
        type(one, @"nihao");
        NSCAssert([first.marked isEqualToString:@"nihao"], @"show pinyin as marked text");
        NSCAssert(visibleCandidatePanel(), @"draw and show the egui panel over Metal");
        NSCAssert(!key(one, @"a", NSEventModifierFlagCommand), @"pass through Command-A");
        NSCAssert(!key(one, @"=", NSEventModifierFlagCommand), @"pass through Command-Equals");
        NSCAssert(key(one, @"=", 0) && key(one, @"-", 0), @"page down and back with = and -");
        NSCAssert([first.marked isEqualToString:@"nihao"], @"paging preserves marked text");
        NSCAssert(key(one, @" ", 0), @"commit the selected candidate");
        NSCAssert([first.committed isEqualToString:@"你好"] && first.marked.length == 0,
                  @"commit Chinese and clear marked text");
        NSCAssert(!visibleCandidatePanel(), @"hide the panel on commit");

        type(one, @"ni");
        [one deactivate];
        NSCAssert(first.marked.length == 0 && !visibleCandidatePanel(), @"cancel on focus loss");
        [two activate:(id<IMKTextInput>)second];
        type(two, @"hao");
        NSCAssert([second.marked isEqualToString:@"hao"], @"use a separate input session");
        NSWindow *panel = visibleCandidatePanel();
        NSCAssert(panel, @"show candidates for the second client");
        NSEvent *click = [NSEvent mouseEventWithType:NSEventTypeLeftMouseDown
            location:NSMakePoint(20, NSHeight(panel.contentView.bounds) - 20)
            modifierFlags:0 timestamp:0 windowNumber:panel.windowNumber context:nil
            eventNumber:0 clickCount:1 pressure:1];
        [panel sendEvent:click];
        NSCAssert([second.committed isEqualToString:@"好"] && !visibleCandidatePanel(),
                  @"commit the egui candidate at its clicked location");
        [two deactivate];
        puts("macOS session, egui Metal panel, shortcuts, focus and click passed");
    }
}
