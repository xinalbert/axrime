#import <Carbon/Carbon.h>
#import <QuartzCore/CAMetalLayer.h>

#include "bridge.h"
#import "controller.h"

static NSString *stringFromText(AxrimeText text) {
    if (text.len == 0) {
        return @"";
    }
    return [[NSString alloc] initWithBytes:text.bytes length:text.len encoding:NSUTF8StringEncoding];
}

static NSScreen *screenForPoint(NSPoint point) {
    for (NSScreen *screen in NSScreen.screens) {
        if (NSPointInRect(point, screen.frame)) {
            return screen;
        }
    }
    return NSScreen.mainScreen;
}

static NSRect frameNextToCaret(NSSize size, NSRect anchor, NSRect visible) {
    const CGFloat x = MAX(NSMinX(visible), MIN(NSMinX(anchor), NSMaxX(visible) - size.width));
    CGFloat y = NSMinY(anchor) - size.height - 4;
    if (y < NSMinY(visible)) {
        y = MIN(NSMaxY(anchor) + 4, NSMaxY(visible) - size.height);
    }
    return NSMakeRect(x, MAX(NSMinY(visible), y), size.width, size.height);
}

@interface AxrimePanelView : NSView
@property(nonatomic, weak) AxrimeClientSession *owner;
@end

@implementation AxrimePanelView
- (BOOL)isFlipped { return YES; }
- (BOOL)acceptsFirstMouse:(NSEvent *)event { return YES; }
- (void)mouseDown:(NSEvent *)event {
    [self.owner selectAtPoint:[self convertPoint:event.locationInWindow fromView:nil]];
}
@end

@interface AxrimeCandidatePanel : NSPanel
@property(nonatomic, readonly) AxrimePanelView *candidateView;
@property(nonatomic, readonly) AxrimePanel *renderer;
- (BOOL)showFor:(AxrimeClientSession *)owner
        session:(const AxrimeSession *)session
         anchor:(NSRect)anchor;
- (void)hideFor:(AxrimeClientSession *)owner;
@end

@implementation AxrimeCandidatePanel {
    CAMetalLayer *_metalLayer;
    BOOL _rendererAttempted;
}

- (instancetype)init {
    self = [super initWithContentRect:NSMakeRect(0, 0, 1, 1)
                          styleMask:NSWindowStyleMaskBorderless | NSWindowStyleMaskNonactivatingPanel
                            backing:NSBackingStoreBuffered
                              defer:NO];
    if (self) {
        self.level = NSFloatingWindowLevel;
        self.hidesOnDeactivate = NO;
        self.hasShadow = YES;
        self.opaque = NO;
        self.backgroundColor = NSColor.clearColor;
        self.collectionBehavior = NSWindowCollectionBehaviorMoveToActiveSpace |
                                  NSWindowCollectionBehaviorFullScreenAuxiliary;
        _candidateView = [[AxrimePanelView alloc] initWithFrame:self.contentView.bounds];
        _metalLayer = [CAMetalLayer layer];
        _candidateView.layer = _metalLayer;
        _candidateView.wantsLayer = YES;
        self.contentView = _candidateView;
    }
    return self;
}

- (BOOL)canBecomeKeyWindow { return NO; }
- (BOOL)canBecomeMainWindow { return NO; }

- (BOOL)showFor:(AxrimeClientSession *)owner
        session:(const AxrimeSession *)session
         anchor:(NSRect)anchor {
    const AxrimePanelSize size = axrime_session_panel_size(session);
    const CGFloat height = size.height;
    if (height == 0 || anchor.size.height <= 0) {
        [self hideFor:owner];
        return NO;
    }
    NSScreen *screen = screenForPoint(anchor.origin);
    if (!screen) {
        [self hideFor:owner];
        return NO;
    }

    [self setFrame:frameNextToCaret(NSMakeSize(size.width, height), anchor, screen.visibleFrame) display:NO];
    _metalLayer.contentsScale = screen.backingScaleFactor;

    if (!_rendererAttempted) {
        _rendererAttempted = YES;
        NSString *languages = [NSLocale.preferredLanguages componentsJoinedByString:@"\n"];
        NSData *data = [languages dataUsingEncoding:NSUTF8StringEncoding];
        const uint8_t *bytes = data.length ? data.bytes : (const uint8_t *)"";
        _renderer = axrime_panel_new((__bridge void *)_metalLayer, (AxrimeText){bytes, data.length});
    }
    NSString *appearance = [self.effectiveAppearance bestMatchFromAppearancesWithNames:
        @[NSAppearanceNameAqua, NSAppearanceNameDarkAqua]];
    BOOL dark = [appearance isEqualToString:NSAppearanceNameDarkAqua];
    if (!_renderer || !axrime_panel_draw(_renderer, session, (float)_metalLayer.contentsScale, dark)) {
        _candidateView.owner = nil;
        [self orderOut:nil];
        return NO;
    }
    _candidateView.owner = owner;
    [self orderFrontRegardless];
    return YES;
}

- (void)hideFor:(AxrimeClientSession *)owner {
    if (_candidateView.owner == owner) {
        _candidateView.owner = nil;
        [self orderOut:nil];
    }
}

- (void)dealloc { axrime_panel_free(_renderer); }
@end

@interface AxrimeModePanel : NSPanel
- (void)showMode:(NSString *)mode forSession:(AxrimeClientSession *)owner anchor:(NSRect)anchor;
- (void)hideFor:(AxrimeClientSession *)owner;
@end

@implementation AxrimeModePanel {
    NSTextField *_label;
    NSTimer *_hideTimer;
    __weak AxrimeClientSession *_owner;
}

- (instancetype)init {
    self = [super initWithContentRect:NSMakeRect(0, 0, 1, 1)
                           styleMask:NSWindowStyleMaskBorderless | NSWindowStyleMaskNonactivatingPanel
                             backing:NSBackingStoreBuffered defer:NO];
    if (self) {
        self.level = NSFloatingWindowLevel;
        self.hidesOnDeactivate = NO;
        self.ignoresMouseEvents = YES;
        self.hasShadow = YES;
        self.opaque = NO;
        self.backgroundColor = NSColor.clearColor;
        self.collectionBehavior = NSWindowCollectionBehaviorMoveToActiveSpace |
                                  NSWindowCollectionBehaviorFullScreenAuxiliary;

        NSBox *box = [[NSBox alloc] initWithFrame:self.contentView.bounds];
        box.boxType = NSBoxCustom;
        box.cornerRadius = 8;
        box.borderWidth = 1;
        box.borderColor = NSColor.separatorColor;
        box.fillColor = NSColor.windowBackgroundColor;
        box.contentViewMargins = NSZeroSize;
        _label = [NSTextField labelWithString:@""];
        _label.font = [NSFont systemFontOfSize:13 weight:NSFontWeightSemibold];
        [box addSubview:_label];
        self.contentView = box;
    }
    return self;
}

- (BOOL)canBecomeKeyWindow { return NO; }
- (BOOL)canBecomeMainWindow { return NO; }

- (void)showMode:(NSString *)mode forSession:(AxrimeClientSession *)owner anchor:(NSRect)anchor {
    const BOOL hasCaret = NSHeight(anchor) > 0;
    NSScreen *screen = screenForPoint(hasCaret ? anchor.origin : NSEvent.mouseLocation);
    if (!screen) {
        return;
    }
    self.title = mode;
    _label.stringValue = mode;
    [_label sizeToFit];
    [_label setFrameOrigin:NSMakePoint(12, 6)];
    const NSSize size = NSMakeSize(NSWidth(_label.frame) + 24, NSHeight(_label.frame) + 12);
    const NSRect visible = screen.visibleFrame;
    const NSRect frame = hasCaret ? frameNextToCaret(size, anchor, visible) :
        NSMakeRect(NSMaxX(visible) - size.width - 16, NSMinY(visible) + 16, size.width, size.height);
    _owner = owner;
    [self setFrame:frame display:YES];
    [self orderFrontRegardless];
    [_hideTimer invalidate];
    _hideTimer = [NSTimer scheduledTimerWithTimeInterval:1.0 target:self
        selector:@selector(dismiss:) userInfo:nil repeats:NO];
}

- (void)dismiss:(__unused NSTimer *)timer {
    [_hideTimer invalidate];
    _hideTimer = nil;
    _owner = nil;
    [self orderOut:nil];
}

- (void)hideFor:(AxrimeClientSession *)owner {
    if (_owner == owner) {
        [self dismiss:nil];
    }
}
@end

static AxrimeCandidatePanel *candidatePanel;
static AxrimeModePanel *modePanel;
// The input mode follows the active input source, while composition belongs to each client.
static BOOL englishMode;

@implementation AxrimeClientSession {
    AxrimeSession *_session;
    BOOL _hasMarkedText;
    BOOL _shiftDown;
    NSUInteger _pendingShiftKey;
    id<IMKTextInput> _client;
}

- (instancetype)init {
    self = [super init];
    if (self) {
        _session = axrime_session_new();
        _pendingShiftKey = NSNotFound;
    }
    return self;
}

- (void)dealloc { axrime_session_free(_session); }

- (void)activate:(id<IMKTextInput>)client {
    if (_client && _client != client) {
        [self cancel];
    }
    _client = client;
}

- (void)deactivate {
    [self cancel];
    _client = nil;
}

- (void)cancel {
    _pendingShiftKey = NSNotFound;
    _shiftDown = NO;
    if (_session) {
        axrime_session_key(_session, 0x1b);
    }
    [candidatePanel hideFor:self];
    [modePanel hideFor:self];
    if (_hasMarkedText) {
        _hasMarkedText = NO;
        [_client setMarkedText:@"" selectionRange:NSMakeRange(0, 0)
              replacementRange:NSMakeRange(NSNotFound, NSNotFound)];
    }
}

- (void)handleModifierChange:(NSEvent *)event {
    const NSUInteger keyCode = event.keyCode;
    const BOOL isShift = keyCode == kVK_Shift || keyCode == kVK_RightShift;
    const BOOL shiftDown = (event.modifierFlags & NSEventModifierFlagShift) != 0;
    const NSEventModifierFlags otherModifiers = NSEventModifierFlagCommand | NSEventModifierFlagControl |
        NSEventModifierFlagOption | NSEventModifierFlagFunction;
    const BOOL shiftAlone = isShift && !(event.modifierFlags & otherModifiers);
    const BOOL tapped = shiftAlone && !shiftDown && _pendingShiftKey == keyCode;
    _pendingShiftKey = shiftAlone && shiftDown && !_shiftDown ? keyCode : NSNotFound;
    _shiftDown = shiftDown;
    if (tapped) {
        englishMode = !englishMode;
        if (englishMode && axrime_session_commit_preedit(_session)) {
            [self updateClient];
        }
        NSRect anchor = NSZeroRect;
        [_client attributesForCharacterIndex:0 lineHeightRectangle:&anchor];
        if (!modePanel) {
            modePanel = [AxrimeModePanel new];
        }
        NSString *mode = englishMode ? NSLocalizedString(@"English", nil) : NSLocalizedString(@"Chinese", nil);
        [modePanel showMode:mode forSession:self anchor:anchor];
    }
}

- (BOOL)handleEvent:(NSEvent *)event {
    if (!_client || !_session) {
        return NO;
    }
    if (event.type == NSEventTypeFlagsChanged) {
        [self handleModifierChange:event];
        return NO;
    }
    _pendingShiftKey = NSNotFound;
    _shiftDown = (event.modifierFlags & NSEventModifierFlagShift) != 0;
    if (englishMode || event.type != NSEventTypeKeyDown) {
        return NO;
    }
    NSEventModifierFlags shortcuts = NSEventModifierFlagCommand | NSEventModifierFlagControl |
                                     NSEventModifierFlagOption;
    if (event.modifierFlags & shortcuts) {
        return NO;
    }
    NSString *characters = event.characters;
    if (characters.length != 1 || !axrime_session_key(_session, [characters characterAtIndex:0])) {
        return NO;
    }
    [self updateClient];
    return YES;
}

- (void)mouseDownAtIndex:(NSUInteger)index {
    _pendingShiftKey = NSNotFound;
    [modePanel hideFor:self];
    if (_hasMarkedText && index != NSNotFound) {
        const NSRange marked = [_client markedRange];
        if (marked.location != NSNotFound && !NSLocationInRange(index, marked)) {
            [self cancel];
        }
    }
}

- (void)selectAtPoint:(NSPoint)point {
    _pendingShiftKey = NSNotFound;
    if (_client && _session && candidatePanel.candidateView.owner == self &&
        axrime_panel_click(candidatePanel.renderer, _session, (float)point.x, (float)point.y)) {
        [self updateClient];
    }
}

- (void)updateClient {
    id<IMKTextInput> client = _client;
    const NSRange replace = NSMakeRange(NSNotFound, NSNotFound);
    NSString *commit = stringFromText(axrime_session_commit(_session));
    if (commit.length) {
        _hasMarkedText = NO;
        [candidatePanel hideFor:self];
        [client insertText:commit replacementRange:replace];
        return;
    }

    NSString *preedit = stringFromText(axrime_session_preedit(_session));
    _hasMarkedText = preedit.length != 0;
    [client setMarkedText:preedit selectionRange:NSMakeRange(preedit.length, 0) replacementRange:replace];
    if (!axrime_session_has_candidates(_session)) {
        [candidatePanel hideFor:self];
        return;
    }
    [modePanel hideFor:self];
    NSRect anchor = NSZeroRect;
    [client attributesForCharacterIndex:0 lineHeightRectangle:&anchor];
    if (!candidatePanel) {
        candidatePanel = [[AxrimeCandidatePanel alloc] init];
    }
    [candidatePanel showFor:self session:_session anchor:anchor];
}
@end

@implementation AxrimeInputController {
    AxrimeClientSession *_composition;
}

- (instancetype)initWithServer:(IMKServer *)server delegate:(id)delegate client:(id)client {
    self = [super initWithServer:server delegate:delegate client:client];
    if (self) {
        _composition = [AxrimeClientSession new];
    }
    return self;
}

- (void)deactivateServer:(id)sender {
    [_composition deactivate];
    [super deactivateServer:sender];
}

- (void)commitComposition:(id)sender {
    [_composition cancel];
}

- (NSUInteger)recognizedEvents:(__unused id)sender {
    return NSEventMaskKeyDown | NSEventMaskKeyUp | NSEventMaskFlagsChanged | NSEventMaskLeftMouseDown;
}

- (BOOL)mouseDownOnCharacterIndex:(NSUInteger)index coordinate:(__unused NSPoint)point
                     withModifier:(__unused NSUInteger)flags continueTracking:(BOOL *)keepTracking
                           client:(id)sender {
    if (keepTracking) {
        *keepTracking = NO;
    }
    [_composition activate:sender];
    [_composition mouseDownAtIndex:index];
    return NO;
}

- (NSMenu *)menu {
    NSString *title = NSLocalizedString(@"Open AxRime Settings…", nil);
    NSMenu *menu = [[NSMenu alloc] initWithTitle:title];
    [menu addItemWithTitle:title action:@selector(showPreferences:) keyEquivalent:@""];
    return menu;
}

- (void)showPreferences:(__unused id)sender {
    NSBundle *bundle = NSBundle.mainBundle;
    NSURL *helper = [bundle URLForAuxiliaryExecutable:@"axrime-settings"];
    NSURL *assets = [bundle.resourceURL URLByAppendingPathComponent:@"settings" isDirectory:YES];
    if (!helper || !assets) {
        NSLog(@"AxRime settings resources are missing from the input method bundle");
        return;
    }
    NSError *error = nil;
    if (![NSTask launchedTaskWithExecutableURL:helper arguments:@[@"--assets", assets.path]
                                        error:&error terminationHandler:nil]) {
        NSLog(@"Could not open AxRime Settings: %@", error);
    }
}

- (BOOL)handleEvent:(NSEvent *)event client:(id)sender {
    [_composition activate:sender];
    return [_composition handleEvent:event];
}
@end
