#import <Carbon/Carbon.h>
#import <QuartzCore/CALayer.h>

#include <sqlite3.h>
#include <sys/stat.h>

#import "controller.h"

// The smoke test controls privacy even if another desktop app uses secure input.
static Boolean secureEventInput;

Boolean AxrimeSmokeSecureEventInputEnabled(void) {
    return secureEventInput;
}

@interface TestClient : NSObject
@property(nonatomic, copy) NSString *marked;
@property(nonatomic, copy) NSAttributedString *attributedMarked;
@property(nonatomic) NSUInteger markedUpdates;
@property(nonatomic, copy) NSString *committed;
@property(nonatomic, copy) NSString *keyboardLayout;
@end

@implementation TestClient
- (void)overrideKeyboardWithKeyboardNamed:(NSString *)name {
    self.keyboardLayout = name;
}
- (void)setMarkedText:(id)text selectionRange:(NSRange)selection replacementRange:(NSRange)replacement {
    (void)replacement;
    self.attributedMarked = [text isKindOfClass:NSAttributedString.class] ? text : nil;
    self.marked = self.attributedMarked ? self.attributedMarked.string : text;
    NSCAssert(selection.location == self.marked.length && selection.length == 0,
              @"keep a collapsed caret at the end of marked text");
    self.markedUpdates++;
}
- (void)insertText:(NSString *)text replacementRange:(NSRange)replacement {
    (void)replacement;
    self.committed = text;
    self.marked = @"";
    self.attributedMarked = nil;
}
- (NSRange)markedRange {
    return NSMakeRange(10, self.marked.length);
}
- (NSDictionary *)attributesForCharacterIndex:(NSUInteger)index lineHeightRectangle:(NSRect *)rect {
    (void)index;
    const NSRect screen = NSScreen.mainScreen.visibleFrame;
    *rect = NSMakeRect(NSMidX(screen), NSMidY(screen), 1, 18);
    return @{};
}
@end

static BOOL keyEvent(AxrimeClientSession *session, NSEventType type, unsigned short keyCode,
                     NSString *text, NSEventModifierFlags flags) {
    NSEvent *event = [NSEvent keyEventWithType:type location:NSZeroPoint
        modifierFlags:flags timestamp:0 windowNumber:0 context:nil characters:text
        charactersIgnoringModifiers:text isARepeat:NO keyCode:keyCode];
    return [session handleEvent:event];
}

static BOOL key(AxrimeClientSession *session, NSString *text, NSEventModifierFlags flags) {
    return keyEvent(session, NSEventTypeKeyDown, 0, text, flags);
}

static void modifier(AxrimeClientSession *session, unsigned short keyCode, NSEventModifierFlags flags) {
    NSEvent *event = [NSEvent keyEventWithType:NSEventTypeFlagsChanged location:NSZeroPoint
        modifierFlags:flags timestamp:0 windowNumber:0 context:nil characters:@""
        charactersIgnoringModifiers:@"" isARepeat:NO keyCode:keyCode];
    NSCAssert(![session handleEvent:event], @"modifier events still reach the client");
}

static void type(AxrimeClientSession *session, NSString *text) {
    for (NSUInteger index = 0; index < text.length; index++) {
        NSCAssert(key(session, [text substringWithRange:NSMakeRange(index, 1)], 0),
                  @"the key should be handled");
    }
}

static void checkChineseMode(AxrimeClientSession *session, TestClient *client) {
    type(session, @"nihao");
    NSCAssert(key(session, @" ", 0) && [client.committed isEqualToString:@"你好"],
              @"compose and commit a Chinese candidate");
}

static void checkGermanMode(AxrimeClientSession *session, TestClient *client) {
    [session activate:(id<IMKTextInput>)client];
    [session setMode:AxrimeModeGerman];
    NSCAssert([client.keyboardLayout isEqualToString:@"com.apple.keylayout.German"],
              @"select the German system keyboard layout");
    type(session, @"Stra");
    NSCAssert(key(session, @"ß", 0) && key(session, @"1", 0) &&
              [client.committed isEqualToString:@"Straße"], @"complete and select a German word");
    type(session, @"Gr");
    NSCAssert(key(session, @"u\u0308", 0) && [client.marked isEqualToString:@"Grü"],
              @"normalize the composed umlaut from AppKit");
    NSCAssert(key(session, @" ", 0) && [client.committed isEqualToString:@"Grü "],
              @"ordinary space commits the typed spelling");
    type(session, @"Hallo");
    [session setMode:AxrimeModePinyin];
    NSCAssert([client.committed isEqualToString:@"Hallo"] && client.marked.length == 0,
              @"changing modes flushes the German word and clears marked text");
    checkChineseMode(session, client);
}

static void checkKoreanMode(AxrimeClientSession *session, TestClient *client) {
    [session activate:(id<IMKTextInput>)client];
    [session setMode:AxrimeModeKorean];
    NSCAssert([client.keyboardLayout isEqualToString:@"com.apple.keylayout.US"],
              @"use the two-set physical keyboard positions");
    type(session, @"gksr");
    NSCAssert([client.committed isEqualToString:@"한"] && [client.marked isEqualToString:@"ㄱ"],
              @"commit the previous syllable and mark the following syllable in one key event");
    type(session, @"mf");
    NSCAssert([client.marked isEqualToString:@"글"], @"show composed Hangul in preedit");
    NSCAssert(key(session, @" ", 0) && [client.committed isEqualToString:@"글 "],
              @"commit a syllable and the typed space");
    type(session, @"rksk");
    NSCAssert([client.committed isEqualToString:@"가"] && [client.marked isEqualToString:@"나"],
              @"move a final consonant into the next syllable when a vowel follows");
    NSCAssert(key(session, @"\x7f", 0) && [client.marked isEqualToString:@"ㄴ"],
              @"backspace removes the last jamo");
    [session setMode:AxrimeModePinyin];
    NSCAssert([client.committed isEqualToString:@"ㄴ"] && !client.marked.length,
              @"switching modes flushes the remaining Hangul composition");
    checkChineseMode(session, client);
}

static NSWindow *waitForCandidateFrameAfter(id previousImage);

static void checkJapaneseMode(AxrimeClientSession *session, TestClient *client, BOOL dictionary) {
    [session activate:(id<IMKTextInput>)client];
    [session setMode:AxrimeModeJapanese];
    NSCAssert([client.keyboardLayout isEqualToString:@"com.apple.keylayout.US"],
              @"use US keys for Japanese romaji");
    type(session, @"konnichiha");
    NSCAssert([client.marked isEqualToString:@"こんにちは"] && key(session, @"\r", 0) &&
              [client.committed isEqualToString:@"こんにちは"], @"compose and commit hiragana");
    if (dictionary) {
        type(session, @"nihon");
        NSCAssert(key(session, @" ", 0) && [client.marked isEqualToString:@"にほん"] &&
                  waitForCandidateFrameAfter(nil), @"render the Japanese conversion candidates");
        NSCAssert(key(session, @"\uF72D", 0) && key(session, @"\uF72C", 0) &&
                  key(session, @"2", 0) && [client.committed isEqualToString:@"二本"],
                  @"convert a Japanese word and select it from the restored candidate page");
    }
    type(session, @"ko-hi-");
    NSCAssert(key(session, @" ", 0) && key(session, @" ", 0) && key(session, @"\r", 0) &&
              [client.committed isEqualToString:@"コーヒー"], @"select katakana");
    type(session, @"kan");
    secureEventInput = true;
    NSCAssert(!key(session, @"j", 0) && !client.marked.length,
              @"clear Japanese preedit in sensitive fields");
    secureEventInput = false;
    type(session, @"nihon");
    [session setMode:AxrimeModePinyin];
    NSCAssert([client.committed isEqualToString:@"にほん"] && !client.marked.length,
              @"finish kana when switching Japanese to Pinyin");
    checkChineseMode(session, client);
}

static void checkPinyinLayout(AxrimeClientSession *session, TestClient *client, NSString *config) {
    NSString *original = [NSString stringWithContentsOfFile:config encoding:NSUTF8StringEncoding error:NULL];
    type(session, @"nih");
    NSString *flypy = @"version: 1\ninput: {candidate_count: 2, learn_from_selection: false, pinyin_layout: flypy}\n";
    NSCAssert([flypy writeToFile:config atomically:YES encoding:NSUTF8StringEncoding error:NULL],
              @"save Flypy during an existing full-pinyin composition");
    type(session, @"ao");
    NSCAssert([client.marked isEqualToString:@"nihao"] && key(session, @"1", 0) && client.marked.length == 0
              && [client.committed isEqualToString:@"你好"], @"finish the full-pinyin composition");

    type(session, @"nihc");
    NSCAssert([client.marked isEqualToString:@"nihc"] && key(session, @"1", 0) && client.marked.length == 0
              && [client.committed isEqualToString:@"你好"], @"use Flypy for the next composition");

    type(session, @"nih");
    NSCAssert([original writeToFile:config atomically:YES encoding:NSUTF8StringEncoding error:NULL],
              @"restore full pinyin during an existing Flypy composition");
    type(session, @"c");
    NSCAssert([client.marked isEqualToString:@"nihc"] && key(session, @"1", 0) && client.marked.length == 0
              && [client.committed isEqualToString:@"你好"], @"finish the Flypy composition");
    checkChineseMode(session, client);
}

static void checkZhuyin(AxrimeClientSession *session, TestClient *client, NSString *config) {
    NSString *original = [NSString stringWithContentsOfFile:config encoding:NSUTF8StringEncoding error:NULL];
    NSString *zhuyin = @"version: 1\ninput: {candidate_count: 2, learn_from_selection: false, pinyin_layout: zhuyin}\n";
    NSCAssert([zhuyin writeToFile:config atomically:YES encoding:NSUTF8StringEncoding error:NULL],
              @"save Daqian Zhuyin");
    type(session, @"1");
    NSCAssert([client.marked isEqualToString:@"ㄅ"] && key(session, @"\x1b", 0),
              @"the first main-row digit starts a Zhuyin composition");
    type(session, @"su3cl3");
    NSCAssert([client.marked isEqualToString:@"ㄋㄧˇㄏㄠˇ"], @"show the spoken syllables and tones");
    NSCAssert(keyEvent(session, NSEventTypeKeyDown, kVK_ANSI_Keypad1, @"1", NSEventModifierFlagNumericPad)
              && [client.committed isEqualToString:@"你好"], @"select the candidate with the numeric keypad");
    NSCAssert([original writeToFile:config atomically:YES encoding:NSUTF8StringEncoding error:NULL],
              @"restore full pinyin");
}

static int learnedCount(NSString *path, const char *text) {
    sqlite3 *database = NULL;
    NSCAssert(sqlite3_open_v2(path.fileSystemRepresentation, &database, SQLITE_OPEN_READONLY, NULL) == SQLITE_OK,
              @"read the profile's learning database");
    sqlite3_stmt *query = NULL;
    NSCAssert(sqlite3_prepare_v2(database, "SELECT count FROM learned_entries WHERE text = ? AND code = 'ni'",
                               -1, &query, NULL) == SQLITE_OK &&
              sqlite3_bind_text(query, 1, text, -1, SQLITE_STATIC) == SQLITE_OK, @"query the selected count");
    int result = sqlite3_step(query);
    NSCAssert(result == SQLITE_ROW || result == SQLITE_DONE, @"read the selected count");
    int count = result == SQLITE_ROW ? sqlite3_column_int(query, 0) : 0;
    sqlite3_finalize(query);
    sqlite3_close(database);
    return count;
}

static void checkLearning(AxrimeClientSession *session, TestClient *client, NSString *config) {
    NSString *enabled = @"version: 1\ninput: {candidate_count: 2}\n";
    NSCAssert([enabled writeToFile:config atomically:YES encoding:NSUTF8StringEncoding error:NULL],
              @"write a temporary config that relies on the learning default");
    NSString *path = [config stringByAppendingString:@".learning.sqlite3"];
    type(session, @"ni");
    NSCAssert(key(session, @"2", 0) && [client.committed isEqualToString:@"妮"],
              @"select the less common candidate");
    NSCAssert(learnedCount(path, "妮") == 1,
              @"persist a completed selection after inserting text");

    secureEventInput = true;
    type(session, @"ni");
    NSCAssert(key(session, @" ", 0) && [client.committed isEqualToString:@"你"],
              @"secure event input bypasses learned ranking");
    NSCAssert(learnedCount(path, "妮") == 1 && learnedCount(path, "你") == 0,
              @"secure event input leaves learning data unchanged");
    secureEventInput = false;

    type(session, @"ni");
    NSCAssert(key(session, @" ", 0) && [client.committed isEqualToString:@"妮"],
              @"restore learned ranking for the next composition");

    NSCAssert(learnedCount(path, "妮") == 2, @"one count added for the next selection");
    NSString *disabled = @"version: 1\ninput: {candidate_count: 2, learn_from_selection: false}\n";
    NSCAssert([disabled writeToFile:config atomically:YES encoding:NSUTF8StringEncoding error:NULL],
              @"turn learning off in the temporary config");
    type(session, @"ni");
    NSCAssert(key(session, @" ", 0) && [client.committed isEqualToString:@"你"],
              @"disabling learning restores original ranking for the next composition");
    NSCAssert(learnedCount(path, "妮") == 2 && learnedCount(path, "你") == 0,
              @"disabling learning prevents new records");
}

static void selectNewPhrase(AxrimeClientSession *session, TestClient *client) {
    type(session, @"nihao");
    NSCAssert(key(session, @"=", 0) && key(session, @"1", 0)
              && [client.marked isEqualToString:@"妮hao"], @"select a non-default prefix");
    NSCAssert(key(session, @" ", 0) && [client.committed isEqualToString:@"妮好"],
              @"commit the newly composed phrase");
}

static void checkPersonalPhrase(AxrimeClientSession *session, TestClient *client, NSString *config) {
    NSString *path = [config stringByAppendingString:@".personal.yaml"];
    selectNewPhrase(session, client);
    NSCAssert(![NSFileManager.defaultManager fileExistsAtPath:path],
              @"disabled learning does not create a personal dictionary");

    NSString *enabled = @"version: 1\ninput: {candidate_count: 2}\n";
    NSCAssert([enabled writeToFile:config atomically:YES encoding:NSUTF8StringEncoding error:NULL],
              @"enable learning with the default setting");
    secureEventInput = true;
    selectNewPhrase(session, client);
    NSCAssert(![NSFileManager.defaultManager fileExistsAtPath:path],
              @"secure event input does not add a personal phrase");
    secureEventInput = false;

    selectNewPhrase(session, client);
    NSString *saved = [NSString stringWithContentsOfFile:path encoding:NSUTF8StringEncoding error:NULL];
    NSCAssert([saved containsString:@"text: 妮好"] && [saved containsString:@"code: ni hao"],
              @"persist the phrase with canonical pinyin in the personal dictionary");
    type(session, @"nihao");
    NSCAssert(key(session, @" ", 0) && [client.committed isEqualToString:@"妮好"],
              @"show the personal phrase on the next composition in an existing session");

    secureEventInput = true;
    type(session, @"nihao");
    NSCAssert(!keyEvent(session, NSEventTypeKeyDown, kVK_ForwardDelete, @"\x7f", NSEventModifierFlagControl),
              @"secure event input passes Control-Delete to the app");
    NSCAssert(key(session, @"\x1b", 0), @"cancel secure preedit");
    secureEventInput = false;
    NSString *secureData = [NSString stringWithContentsOfFile:path encoding:NSUTF8StringEncoding error:NULL];
    NSCAssert([secureData isEqualToString:saved], @"secure input leaves personal words unchanged");

    type(session, @"nihao");
    NSCAssert(!keyEvent(session, NSEventTypeKeyDown, kVK_ForwardDelete, @"\x7f",
                       NSEventModifierFlagControl | NSEventModifierFlagShift),
              @"other modifier combinations still reach the client");
    NSCAssert(keyEvent(session, NSEventTypeKeyDown, kVK_ForwardDelete, @"\x7f", NSEventModifierFlagControl),
              @"Control-Delete deletes the highlighted personal phrase");
    NSCAssert([client.marked isEqualToString:@"nihao"] && [client.committed isEqualToString:@"妮好"],
              @"deletion keeps preedit and does not insert text");
    NSString *updated = [NSString stringWithContentsOfFile:path encoding:NSUTF8StringEncoding error:NULL];
    NSCAssert(updated && ![updated containsString:@"text: 妮好"], @"delete the persisted entry");
    NSCAssert(key(session, @" ", 0) && [client.committed isEqualToString:@"你好"],
              @"refresh the candidates before the next key");
    checkChineseMode(session, client);
}

static BOOL waitForDictionaryWord(AxrimeClientSession *session, TestClient *client, NSString *word) {
    NSDate *deadline = [NSDate dateWithTimeIntervalSinceNow:3];
    do {
        type(session, @"ni");
        NSCAssert(key(session, @" ", 0), @"commit the highlighted candidate");
        if ([client.committed isEqualToString:word]) {
            return YES;
        }
        [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.05]];
    } while (deadline.timeIntervalSinceNow > 0);
    return NO;
}

static void checkDictionaryReload(AxrimeClientSession *session, TestClient *client, NSString *config,
                                  AxrimeInputController *controller, NSMenuItem *redeployItem) {
    NSString *disabled = @"version: 1\ninput: {candidate_count: 2, learn_from_selection: false}\n";
    NSCAssert([disabled writeToFile:config atomically:YES encoding:NSUTF8StringEncoding error:NULL],
              @"turn learning off for the dictionary replay");
    NSString *path = [config stringByAppendingString:@".pinyin.dict.yaml"];
    NSString *header = @"name: reload\nversion: \"1\"\n...\n";
    NSString *dictionary = [header stringByAppendingString:@"拟\tni\t100\n泥\tni\t90\n腻\tni\t80\n"];

    type(session, @"n");
    NSCAssert([dictionary writeToFile:path atomically:YES encoding:NSUTF8StringEncoding error:NULL],
              @"replace the managed dictionary as import does");
    TestClient *other = [TestClient new];
    AxrimeClientSession *second = [[AxrimeClientSession alloc] initWithInputController:controller];
    [second activate:(id<IMKTextInput>)other];
    NSCAssert(waitForDictionaryWord(second, other, @"拟"), @"load the imported dictionary automatically");
    [second deactivate];
    type(session, @"i");
    NSCAssert([client.marked isEqualToString:@"ni"] &&
              key(session, @"2", 0) && [client.committed isEqualToString:@"妮"],
              @"continue an existing composition against its original dictionary and number keys");
    type(session, @"ni");
    NSCAssert(key(session, @"=", 0) && [client.marked isEqualToString:@"ni"] &&
              key(session, @"1", 0) && [client.committed isEqualToString:@"腻"],
              @"use the imported dictionary for the next composition and page");

    struct stat metadata;
    NSCAssert(stat(path.fileSystemRepresentation, &metadata) == 0, @"get the cached file revision");
    FILE *file = fopen(path.fileSystemRepresentation, "r+");
    NSCAssert(file && fseek(file, (long)header.length, SEEK_SET) == 0 &&
              fwrite("逆", sizeof("逆") - 1, 1, file) == 1 && fflush(file) == 0,
              @"replace one word without changing the file size or inode");
    const struct timespec times[] = {metadata.st_atimespec, metadata.st_mtimespec};
    NSCAssert(futimens(fileno(file), times) == 0 && fclose(file) == 0, @"preserve the file timestamp");
    NSCAssert([NSApp sendAction:redeployItem.action to:controller from:redeployItem],
              @"run the redeploy menu action");
    NSCAssert(waitForDictionaryWord(session, client, @"逆"), @"redeploy reloads the file on request");

    NSCAssert([NSFileManager.defaultManager removeItemAtPath:path error:NULL],
              @"remove the imported dictionary as reset does");
    NSCAssert(waitForDictionaryWord(session, client, @"你"), @"automatically restore the built-in dictionary");
}

static NSWindow *candidatePanel(void) {
    NSWindow *panel = nil;
    for (NSWindow *window in NSApp.windows) {
        if ([NSStringFromClass(window.class) isEqualToString:@"AxrimeCandidatePanel"]) {
            NSCAssert(!panel, @"sessions share one candidate window");
            panel = window;
        }
    }
    return panel;
}

static NSWindow *visibleCandidatePanel(void) {
    NSWindow *panel = candidatePanel();
    return panel.isVisible ? panel : nil;
}

static NSWindow *waitForCandidateFrameAfter(id previousImage) {
    NSDate *deadline = [NSDate dateWithTimeIntervalSinceNow:2];
    while ([deadline timeIntervalSinceNow] > 0) {
        NSWindow *panel = visibleCandidatePanel();
        id image = panel.contentView.layer.contents;
        if (image && image != previousImage) {
            return panel;
        }
        [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.005]];
    }
    return nil;
}

static void checkCandidateAlpha(NSWindow *panel) {
    CGImageRef image = (__bridge CGImageRef)panel.contentView.layer.contents;
    CFDataRef data = CGDataProviderCopyData(CGImageGetDataProvider(image));
    const UInt8 *pixels = CFDataGetBytePtr(data);
    const size_t center = (CGImageGetHeight(image) / 2) * CGImageGetBytesPerRow(image) +
                          (CGImageGetWidth(image) / 2) * 4;
    NSCAssert(pixels[3] == 0 && pixels[center + 3] == 255,
              @"the candidate image has transparent corners and an opaque interior");
    CFRelease(data);
}

static NSPanel *visibleModePanel(void) {
    for (NSWindow *window in NSApp.windows) {
        if ([NSStringFromClass(window.class) isEqualToString:@"AxrimeModePanel"] && window.isVisible) {
            return (NSPanel *)window;
        }
    }
    return nil;
}

static NSString *visibleModeLabel(void) {
    NSBox *box = (NSBox *)visibleModePanel().contentView;
    NSView *view = box.contentView.subviews.firstObject;
    return [view isKindOfClass:NSTextField.class] ? ((NSTextField *)view).stringValue : nil;
}

int main(int argc, const char *argv[]) {
    @autoreleasepool {
        NSCAssert(argc == 2 || argc == 3, @"pass the icon path and optional temporary test config path");
        NSImage *icon = [[NSImage alloc] initWithContentsOfFile:@(argv[1])];
        NSCAssert(NSEqualSizes(icon.size, NSMakeSize(16, 16)),
                  @"the input source icon must fit a standard menu row");
        [NSApplication sharedApplication];
        NSCAssert(NSScreen.mainScreen, @"the test needs a macOS window server");
        AxrimeInputController *controller = [AxrimeInputController alloc];
        NSMenuItem *settingsItem = [controller.menu itemWithTag:0];
        NSCAssert(settingsItem.action == @selector(showPreferences:) &&
                  [settingsItem.title isEqualToString:NSLocalizedString(@"Open AxRime Settings…", nil)],
                  @"the input source menu exposes AxRime settings");
        NSMenu *menu = controller.menu;
        NSInteger redeployIndex = [menu indexOfItemWithTarget:nil andAction:@selector(redeploy:)];
        NSCAssert(redeployIndex >= 0, @"the input source menu exposes redeploy");
        NSMenuItem *redeployItem = [menu itemAtIndex:redeployIndex];
        TestClient *first = [TestClient new];
        TestClient *second = [TestClient new];
        AxrimeClientSession *one = [[AxrimeClientSession alloc] initWithInputController:controller];
        AxrimeClientSession *two = [[AxrimeClientSession alloc] initWithInputController:controller];

        NSCAssert(!candidatePanel(), @"do not create a window in session initialization");
        [one activate:(id<IMKTextInput>)first];
        [one deactivate];
        NSDate *panelDeadline = [NSDate dateWithTimeIntervalSinceNow:2];
        while (!candidatePanel() && panelDeadline.timeIntervalSinceNow > 0) {
            [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.005]];
        }
        NSWindow *preparedPanel = candidatePanel();
        NSCAssert(preparedPanel && !preparedPanel.isVisible && preparedPanel.ignoresMouseEvents &&
                  !preparedPanel.isKeyWindow && !preparedPanel.isMainWindow &&
                  !preparedPanel.contentView.layer.contents,
                  @"prepare an empty, noninteractive window even after deactivation");

        [one activate:(id<IMKTextInput>)first];
        NSCAssert(!key(one, @"-", 0) && !key(one, @"=", 0),
                  @"pass punctuation through outside composition");
        type(one, @"nihao");
        NSCAssert([first.marked isEqualToString:@"nihao"], @"show pinyin as marked text");
        const NSRange range = NSMakeRange(0, first.marked.length);
        const NSDictionary *style = [controller markForStyle:kTSMHiliteSelectedRawText atRange:range];
        NSRange styledRange = NSMakeRange(0, 0);
        NSDictionary *attributes = [first.attributedMarked attributesAtIndex:0 effectiveRange:&styledRange];
        NSCAssert([attributes[NSUnderlineStyleAttributeName] isEqual:style[NSUnderlineStyleAttributeName]] &&
                  attributes[NSMarkedClauseSegmentAttributeName] &&
                  !attributes[NSBackgroundColorAttributeName] && NSEqualRanges(styledRange, range),
                  @"send the system's underlined raw-input style across the whole preedit");
        NSCAssert(!visibleCandidatePanel(), @"typing returns before the first frame is presented");
        NSWindow *verticalPanel = waitForCandidateFrameAfter(nil);
        NSCAssert(verticalPanel == preparedPanel && !verticalPanel.isKeyWindow &&
                  !verticalPanel.isMainWindow && !verticalPanel.ignoresMouseEvents,
                  @"show the prepared window and accept candidate clicks without taking focus");
        NSCAssert(!verticalPanel.isOpaque && !verticalPanel.contentView.layer.isOpaque,
                  @"the window and image layer must preserve the rounded corners' alpha");
        checkCandidateAlpha(verticalPanel);
        const CGFloat verticalHeight = NSHeight(verticalPanel.frame);
        if (argc == 3) {
            NSString *horizontal = @"version: 1\ninput: {candidate_count: 2, learn_from_selection: false}\n"
                                    @"appearance: {theme: dark, layout: horizontal, background: '#182018', highlight: '#ccddbb'}\n";
            const BOOL saved = [horizontal writeToFile:@(argv[2]) atomically:YES encoding:NSUTF8StringEncoding error:NULL];
            NSCAssert(saved, @"write the temporary candidate appearance config");
        }
        NSCAssert(!key(one, @"a", NSEventModifierFlagCommand), @"pass through Command-A");
        NSCAssert(!key(one, @"=", NSEventModifierFlagCommand), @"pass through Command-Equals");
        id displayedImage = verticalPanel.contentView.layer.contents;
        const NSUInteger markedUpdates = first.markedUpdates;
        NSCAssert(key(one, @"=", 0), @"page down with =");
        NSCAssert(verticalPanel.isVisible && verticalPanel.contentView.layer.contents == displayedImage,
                  @"keep the last complete image visible during redraw");
        NSCAssert(first.markedUpdates == markedUpdates, @"paging does not resend unchanged marked text");
        [one selectAtPoint:NSMakePoint(20, 20)];
        NSCAssert(first.committed.length == 0 && [first.marked isEqualToString:@"nihao"],
                  @"a click cannot select from the previous frame while the new page is pending");
        NSCAssert(key(one, @"-", 0), @"page up with - before the pending frame is presented");
        NSWindow *returned = waitForCandidateFrameAfter(displayedImage);
        NSCAssert(returned && NSHeight(returned.frame) == verticalHeight,
                  @"paging keeps the appearance in use when composition began");
        NSCAssert([first.marked isEqualToString:@"nihao"], @"paging preserves marked text");
        NSCAssert(key(one, @" ", 0), @"commit the selected candidate");
        NSCAssert([first.committed isEqualToString:@"你好"] && first.marked.length == 0,
                  @"commit Chinese and clear marked text");
        NSCAssert(!visibleCandidatePanel(), @"hide the panel on commit");

        type(one, @"nh");
        NSCAssert(waitForCandidateFrameAfter(nil), @"display abbreviated Pinyin matches");
        NSCAssert(key(one, @"1", 0) && [first.committed isEqualToString:@"你好"] &&
                  first.marked.length == 0, @"select the abbreviated candidate");
        type(one, @"vvv");
        NSCAssert(waitForCandidateFrameAfter(nil), @"keep the panel visible for unmatched input");
        NSCAssert(key(one, @"1", 0) && [first.committed isEqualToString:@"vvv"] &&
                  first.marked.length == 0 && !visibleCandidatePanel(),
                  @"show and commit the literal candidate");

        type(one, @"nihao");
        NSCAssert(key(one, @",", 0) && [first.committed isEqualToString:@"你好，"] &&
                  first.marked.length == 0 && !visibleCandidatePanel(),
                  @"commit the current candidate and punctuation together");
        NSCAssert(!keyEvent(one, NSEventTypeKeyDown, kVK_ANSI_KeypadDecimal, @".",
                           NSEventModifierFlagNumericPad), @"preserve the keypad decimal");
        NSCAssert(key(one, @"<", NSEventModifierFlagShift) && [first.committed isEqualToString:@"《"],
                  @"convert shifted punctuation in Chinese mode");
        NSCAssert(!key(one, @",", NSEventModifierFlagCommand) &&
                  !key(one, @".", NSEventModifierFlagControl) &&
                  !key(one, @"?", NSEventModifierFlagOption),
                  @"preserve application punctuation shortcuts");

        type(one, @"v123");
        NSCAssert(keyEvent(one, NSEventTypeKeyDown, kVK_ANSI_KeypadDecimal, @".",
                           NSEventModifierFlagNumericPad), @"edit an amount with the keypad decimal");
        type(one, @"45");
        NSCAssert(key(one, @" ", 0) && [first.committed isEqualToString:@"壹佰贰拾叁元肆角伍分"],
                  @"commit an amount after typing all of its digits");
        type(one, @"v=(");
        type(one, @"2+3)*4");
        NSCAssert(key(one, @" ", 0) && [first.committed isEqualToString:@"20"],
                  @"commit a calculator result");
        type(one, @"u+1");
        NSCAssert(key(one, @"F", NSEventModifierFlagShift), @"type uppercase hex in a Unicode code");
        type(one, @"600");
        NSCAssert(waitForCandidateFrameAfter(nil), @"render the Unicode candidate");
        [one selectAtPoint:NSMakePoint(20, 16)];
        NSCAssert([first.committed isEqualToString:@"😀"] && first.marked.length == 0,
                  @"click the candidate while digits remain assigned to Unicode input");

        type(one, @"u+1fae0");
        NSWindow *emojiPanel = waitForCandidateFrameAfter(nil);
        NSCAssert(emojiPanel, @"show a Unicode candidate without a bundled emoji image");
        CGImageRef emojiImage = (__bridge CGImageRef)emojiPanel.contentView.layer.contents;
        CFDataRef emojiData = CGDataProviderCopyData(CGImageGetDataProvider(emojiImage));
        const UInt8 *emojiPixels = CFDataGetBytePtr(emojiData);
        BOOL foundEmojiColor = NO;
        for (CFIndex i = 0; i + 3 < CFDataGetLength(emojiData); i += 4) {
            if (emojiPixels[i] < 120 && emojiPixels[i + 1] > 110 && emojiPixels[i + 2] > 180) {
                foundEmojiColor = YES;
                break;
            }
        }
        CFRelease(emojiData);
        NSCAssert(foundEmojiColor, @"draw the melting face in color using the system emoji font");
        [one selectAtPoint:NSMakePoint(20, 16)];
        NSCAssert([first.committed isEqualToString:@"🫠"] && first.marked.length == 0,
                  @"click the system-rendered emoji to commit the original text");

        if (argc == 3) {
            type(one, @"daxiao");
            NSCAssert(key(one, @"2", 0) && [first.committed isEqualToString:@"大笑"],
                      @"preserve the keyword's original number key");
            type(one, @"daxiao");
            NSCAssert(key(one, @"=", 0), @"page to the keyword emoji");
            NSCAssert(waitForCandidateFrameAfter(nil), @"render the keyword emoji page");
            [one selectAtPoint:NSMakePoint(20, 16)];
            NSCAssert([first.committed isEqualToString:@"🤣"] && first.marked.length == 0,
                      @"click the keyword emoji to commit and clear composition");
        }

        type(one, @"nihao");
        NSCAssert(key(one, @"\r", 0) && [first.committed isEqualToString:@"nihao"] && first.marked.length == 0,
                  @"Return commits the typed letters even when Chinese candidates are available");
        type(one, @"python");
        NSCAssert(key(one, @"\x03", NSEventModifierFlagNumericPad) && [first.committed isEqualToString:@"python"],
                  @"keypad Enter preserves the typed case instead of selecting Python");
        NSCAssert(!key(one, @"\r", 0) && !key(one, @"\x03", NSEventModifierFlagNumericPad),
                  @"Return and keypad Enter reach the client when there is no composition");

        type(one, @"ni");
        [one deactivate];
        NSCAssert(first.marked.length == 0 && !visibleCandidatePanel(), @"cancel on focus loss");
        [two activate:(id<IMKTextInput>)second];
        type(two, @"hao");
        NSCAssert([second.marked isEqualToString:@"hao"], @"use a separate input session");
        NSWindow *panel = waitForCandidateFrameAfter(nil);
        NSCAssert(panel == preparedPanel, @"reuse the candidate window for the second client");
        if (argc == 3) {
            NSCAssert(NSHeight(panel.frame) < verticalHeight, @"read horizontal layout for new composition");
        }
        NSEvent *click = [NSEvent mouseEventWithType:NSEventTypeLeftMouseDown
            location:NSMakePoint(20, NSHeight(panel.contentView.bounds) - 20)
            modifierFlags:0 timestamp:0 windowNumber:panel.windowNumber context:nil
            eventNumber:0 clickCount:1 pressure:1];
        [panel sendEvent:click];
        NSCAssert([second.committed isEqualToString:@"好"] && !visibleCandidatePanel(),
                  @"commit the egui candidate at its clicked location");
        [two deactivate];
        [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.05]];
        NSCAssert(!visibleCandidatePanel(), @"queued frames cannot reopen the panel after commit or deactivation");

        [one activate:(id<IMKTextInput>)first];
        type(one, @"niha");
        NSCAssert(keyEvent(one, NSEventTypeKeyDown, kVK_ANSI_O, @"o", 0), @"compose the last letter");
        modifier(one, kVK_Shift, NSEventModifierFlagShift);
        NSCAssert([first.marked isEqualToString:@"nihao"], @"Shift down leaves the composition active");
        NSCAssert(!keyEvent(one, NSEventTypeKeyUp, kVK_ANSI_O, @"o", NSEventModifierFlagShift),
                  @"pass the previous letter release to the client");
        modifier(one, kVK_Shift, 0);
        NSCAssert([first.committed isEqualToString:@"nihao"] && first.marked.length == 0,
                  @"Shift commits the preedit when switching to English");
        NSCAssert(!visibleCandidatePanel(), @"hide Chinese candidates in English mode");
        NSPanel *modePanel = visibleModePanel();
        NSCAssert(modePanel && modePanel.ignoresMouseEvents && !modePanel.canBecomeKeyWindow,
                  @"show the mode indicator without taking focus or clicks");
        NSCAssert([visibleModeLabel() isEqualToString:@"A"], @"show A for English mode");
        NSCAssert(([controller recognizedEvents:nil] & NSEventMaskFlagsChanged) != 0,
                  @"subscribe to modifier events through InputMethodKit");
        NSCAssert(!key(one, @"n", 0) && !key(one, @",", 0) && !key(one, @"?", NSEventModifierFlagShift)
                  && !key(one, @"-", 0) && !key(one, @" ", 0),
                  @"pass English text and punctuation through to the client");

        [one deactivate];
        NSCAssert(!visibleModePanel(), @"dismiss the mode indicator on focus loss");
        [two activate:(id<IMKTextInput>)second];
        NSCAssert(!key(two, @"h", 0), @"keep English mode across clients");
        modifier(two, kVK_RightShift, NSEventModifierFlagShift);
        modifier(two, kVK_RightShift, 0);
        NSCAssert([visibleModeLabel() isEqualToString:@"中"], @"show 中 for Chinese mode");
        [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:1.25]];
        NSCAssert(!visibleModePanel(), @"dismiss the mode indicator automatically");
        modifier(two, kVK_Shift, NSEventModifierFlagShift);
        NSCAssert(!key(two, @"A", NSEventModifierFlagShift), @"pass Shift-A through");
        modifier(two, kVK_Shift, 0);
        NSCAssert(!visibleModePanel(), @"Shift-A does not show an indicator");
        checkChineseMode(two, second);
        modifier(two, kVK_Shift, NSEventModifierFlagShift);
        modifier(two, kVK_Command, NSEventModifierFlagShift | NSEventModifierFlagCommand);
        modifier(two, kVK_Command, NSEventModifierFlagShift);
        modifier(two, kVK_Shift, 0);
        checkChineseMode(two, second);
        modifier(two, kVK_Shift, NSEventModifierFlagShift);
        modifier(two, kVK_RightShift, NSEventModifierFlagShift);
        modifier(two, kVK_Shift, NSEventModifierFlagShift);
        modifier(two, kVK_RightShift, 0);
        checkChineseMode(two, second);
        modifier(two, kVK_Shift, NSEventModifierFlagShift);
        [two deactivate];
        [two activate:(id<IMKTextInput>)second];
        modifier(two, kVK_Shift, 0);
        checkChineseMode(two, second);

        modifier(two, kVK_ANSI_A, NSEventModifierFlagShift);
        modifier(two, kVK_ANSI_A, 0);
        NSCAssert([visibleModeLabel() isEqualToString:@"A"] && !key(two, @"n", 0),
                  @"infer Shift when flagsChanged has a zero keycode");
        modifier(two, kVK_ANSI_A, NSEventModifierFlagShift);
        modifier(two, kVK_RightShift, 0);
        checkChineseMode(two, second);

        type(two, @"nihao");
        modifier(two, kVK_Shift, NSEventModifierFlagShift);
        modifier(two, kVK_Shift, NSEventModifierFlagShift);
        modifier(two, kVK_Shift, 0);
        NSCAssert([second.committed isEqualToString:@"nihao"] && second.marked.length == 0 &&
                  [visibleModeLabel() isEqualToString:@"A"] && !key(two, @"n", 0),
                  @"a repeated Shift press notification still switches to English on release");
        modifier(two, kVK_Shift, 0);
        NSCAssert(!key(two, @"n", 0), @"a repeated release does not switch twice");
        modifier(two, kVK_ANSI_A, NSEventModifierFlagShift);
        modifier(two, kVK_ANSI_A, 0);
        NSCAssert([visibleModeLabel() isEqualToString:@"中"], @"infer Shift when flagsChanged has a zero keycode");
        checkChineseMode(two, second);
        modifier(two, kVK_ANSI_A, NSEventModifierFlagShift);
        NSCAssert(!keyEvent(two, NSEventTypeKeyDown, kVK_ANSI_A, @"A", NSEventModifierFlagShift),
                  @"Shift-A still reaches the client when the modifier uses a zero keycode");
        modifier(two, kVK_ANSI_A, 0);
        checkChineseMode(two, second);
        modifier(two, kVK_ANSI_A, 0);
        modifier(two, kVK_ANSI_A, NSEventModifierFlagControl);
        modifier(two, kVK_ANSI_A, NSEventModifierFlagShift | NSEventModifierFlagControl);
        modifier(two, kVK_ANSI_A, 0);
        checkChineseMode(two, second);

        type(two, @"nihao");
        modifier(two, kVK_Shift, NSEventModifierFlagShift);
        [two mouseDownAtIndex:11];
        modifier(two, kVK_Shift, 0);
        NSCAssert([second.marked isEqualToString:@"nihao"], @"clicking within marked text preserves composition");
        [two mouseDownAtIndex:30];
        NSCAssert(second.marked.length == 0 && !visibleCandidatePanel(), @"clicking outside marked text cancels it");
        checkChineseMode(two, second);
        if (argc == 3) {
            checkPinyinLayout(two, second, @(argv[2]));
            checkZhuyin(two, second, @(argv[2]));
            checkLearning(two, second, @(argv[2]));
            checkPersonalPhrase(two, second, @(argv[2]));
            checkDictionaryReload(two, second, @(argv[2]), controller, redeployItem);
        }
        [two deactivate];
        checkGermanMode(one, first);
        checkKoreanMode(one, first);
        checkJapaneseMode(one, first, argc == 3);
        [one deactivate];
        puts("macOS session, candidate panel, shortcuts, focus, click, Shift, spelling, learning, dictionary reload, German, Korean and Japanese passed");
    }
}
