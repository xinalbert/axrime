#import <Carbon/Carbon.h>
#import <CoreText/CoreText.h>
#import <QuartzCore/CALayer.h>
#import <QuartzCore/CATransaction.h>

#include "bridge.h"
#import "controller.h"

static NSString *stringFromText(AxrimeText text) {
    if (text.len == 0) {
        return @"";
    }
    return [[NSString alloc] initWithBytes:text.bytes length:text.len encoding:NSUTF8StringEncoding];
}

static bool rasterizeSystemEmoji(AxrimeText text, uint8_t *rgba, size_t side) {
    CTFontRef font = CTFontCreateWithName(CFSTR("AppleColorEmoji"), (CGFloat)side * 0.8, NULL);
    NSAttributedString *emoji = [[NSAttributedString alloc]
        initWithString:stringFromText(text)
        attributes:@{(__bridge NSString *)kCTFontAttributeName: (__bridge id)font}];
    CFRelease(font);
    CTLineRef line = CTLineCreateWithAttributedString((__bridge CFAttributedStringRef)emoji);
    CFArrayRef runs = CTLineGetGlyphRuns(line);
    bool drawn = false;
    if (CFArrayGetCount(runs) == 1 && CTLineGetGlyphCount(line) == 1) {
        CTRunRef run = (CTRunRef)CFArrayGetValueAtIndex(runs, 0);
        CTFontRef runFont = CFDictionaryGetValue(CTRunGetAttributes(run), kCTFontAttributeName);
        if (runFont && (CTFontGetSymbolicTraits(runFont) & kCTFontTraitColorGlyphs)) {
            CGColorSpaceRef colorSpace = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
            CGContextRef bitmap = CGBitmapContextCreate(rgba, side, side, 8, side * 4, colorSpace,
                kCGBitmapByteOrder32Big | kCGImageAlphaPremultipliedLast);
            CGColorSpaceRelease(colorSpace);
            if (bitmap) {
                const CGRect bounds = CTLineGetImageBounds(line, bitmap);
                if (!CGRectIsEmpty(bounds)) {
                    CGContextSetTextPosition(bitmap, (CGFloat)side / 2.0 - CGRectGetMidX(bounds),
                                             (CGFloat)side / 2.0 - CGRectGetMidY(bounds));
                    CTLineDraw(line, bitmap);
                    drawn = true;
                }
                CGContextRelease(bitmap);
            }
        }
    }
    CFRelease(line);
    return drawn;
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
@end

@implementation AxrimeCandidatePanel

- (instancetype)init {
    self = [super initWithContentRect:NSMakeRect(0, 0, 1, 1)
                          styleMask:NSWindowStyleMaskBorderless | NSWindowStyleMaskNonactivatingPanel
                            backing:NSBackingStoreBuffered
                              defer:NO];
    if (self) {
        self.level = NSFloatingWindowLevel;
        self.hidesOnDeactivate = NO;
        self.ignoresMouseEvents = YES;
        self.hasShadow = YES;
        self.opaque = NO;
        self.backgroundColor = NSColor.clearColor;
        self.collectionBehavior = NSWindowCollectionBehaviorMoveToActiveSpace |
                                  NSWindowCollectionBehaviorFullScreenAuxiliary;
        _candidateView = [[AxrimePanelView alloc] initWithFrame:self.contentView.bounds];
        _candidateView.wantsLayer = YES;
        _candidateView.layer.opaque = NO;
        self.contentView = _candidateView;
    }
    return self;
}

- (BOOL)canBecomeKeyWindow { return NO; }
- (BOOL)canBecomeMainWindow { return NO; }
@end

@interface AxrimeCandidateFrame : NSObject
@property(nonatomic, readonly) AxrimePanelPage *page;
@property(nonatomic, readonly) CGFloat scale;
@property(nonatomic, readonly) CGFloat maxWidth;
@property(nonatomic, readonly) BOOL dark;
@property(nonatomic, readonly) CGImageRef image;
@property(nonatomic, readonly) AxrimePanelHits *hits;
- (instancetype)initWithPage:(AxrimePanelPage *)page scale:(CGFloat)scale dark:(BOOL)dark maxWidth:(CGFloat)maxWidth;
- (void)renderWith:(AxrimePanel *)renderer;
@end

@implementation AxrimeCandidateFrame

- (instancetype)initWithPage:(AxrimePanelPage *)page scale:(CGFloat)scale dark:(BOOL)dark maxWidth:(CGFloat)maxWidth {
    if ((self = [super init])) {
        _page = page;
        _scale = scale;
        _dark = dark;
        _maxWidth = maxWidth;
    }
    return self;
}

- (void)renderWith:(AxrimePanel *)renderer {
    const AxrimePanelPixels pixels = axrime_panel_draw(renderer, _page, (float)_scale, _dark, (float)_maxWidth);
    _hits = pixels.hits;
    const size_t stride = (size_t)pixels.width * 4;
    NSData *data = [NSData dataWithBytes:pixels.bytes length:stride * pixels.height];
    CGDataProviderRef provider = CGDataProviderCreateWithCFData((__bridge CFDataRef)data);
    if (!provider) {
        return;
    }
    CGColorSpaceRef colorSpace = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    const CGBitmapInfo format = kCGBitmapByteOrder32Little | kCGImageAlphaPremultipliedFirst;
    _image = CGImageCreate(pixels.width, pixels.height, 8, 32, stride, colorSpace, format,
        provider, NULL, false, kCGRenderingIntentDefault);
    CGColorSpaceRelease(colorSpace);
    CGDataProviderRelease(provider);
}

- (void)dealloc {
    if (_image) {
        CGImageRelease(_image);
    }
    if (_hits) {
        axrime_panel_hits_free(_hits);
    }
    axrime_panel_page_free(_page);
}
@end

@interface AxrimeCandidatePresenter : NSObject
- (void)showFor:(AxrimeClientSession *)owner session:(const AxrimeSession *)session anchor:(NSRect)anchor;
- (void)hideFor:(AxrimeClientSession *)owner;
- (BOOL)clickFor:(AxrimeClientSession *)owner session:(AxrimeSession *)session point:(NSPoint)point;
@end

@implementation AxrimeCandidatePresenter {
    AxrimeCandidatePanel *_panel;
    dispatch_queue_t _renderQueue;
    AxrimePanel *_renderer;  // Accessed only on the render queue until deallocation.
    __weak AxrimeClientSession *_owner;
    AxrimeCandidateFrame *_requested;
    AxrimeCandidateFrame *_displayed;
    NSRect _anchor;
    NSRect _visibleFrame;
    BOOL _rendering;
}

- (instancetype)init {
    if ((self = [super init])) {
        _renderQueue = dispatch_queue_create("org.axrime.candidates", DISPATCH_QUEUE_SERIAL);
        dispatch_async(_renderQueue, ^{
            @autoreleasepool {
                NSString *languages = [NSLocale.preferredLanguages componentsJoinedByString:@"\n"];
                NSData *data = [languages dataUsingEncoding:NSUTF8StringEncoding];
                const uint8_t *bytes = data.length ? data.bytes : (const uint8_t *)"";
                self->_renderer = axrime_panel_new((AxrimeText){bytes, data.length}, rasterizeSystemEmoji);
            }
        });
        // Create the hidden window on the AppKit queue before the first frame needs it.
        dispatch_async(dispatch_get_main_queue(), ^{
            [self preparePanel];
        });
    }
    return self;
}

- (void)preparePanel {
    if (!_panel) {
        _panel = [AxrimeCandidatePanel new];
    }
}

- (void)showFor:(AxrimeClientSession *)owner session:(const AxrimeSession *)session anchor:(NSRect)anchor {
    NSScreen *screen = NSHeight(anchor) > 0 ? screenForPoint(anchor.origin) : nil;
    if (!screen) {
        [self hideFor:owner];
        return;
    }

    const CGFloat scale = screen.backingScaleFactor;
    const NSRect visibleFrame = screen.visibleFrame;
    const CGFloat maxWidth = NSWidth(visibleFrame);
    NSString *appearance = [NSApp.effectiveAppearance bestMatchFromAppearancesWithNames:
        @[NSAppearanceNameAqua, NSAppearanceNameDarkAqua]];
    const BOOL dark = [appearance isEqualToString:NSAppearanceNameDarkAqua];
    if (_owner != owner) {
        [self hideFor:_owner];
    }
    AxrimeCandidateFrame *request = _requested;
    if (!request || request.scale != scale || request.dark != dark || request.maxWidth != maxWidth ||
        !axrime_panel_page_matches(request.page, session)) {
        AxrimePanelPage *page = axrime_panel_page_new(session);
        if (!page) {
            [self hideFor:owner];
            return;
        }
        request = [[AxrimeCandidateFrame alloc] initWithPage:page scale:scale dark:dark maxWidth:maxWidth];
        _requested = request;
        _owner = owner;
    }
    const BOOL moved = !NSEqualRects(_anchor, anchor) || !NSEqualRects(_visibleFrame, visibleFrame);
    _anchor = anchor;
    _visibleFrame = visibleFrame;
    if (_displayed == request) {
        if (moved) {
            dispatch_async(dispatch_get_main_queue(), ^{
                if (self->_displayed == request && self->_requested == request) {
                    [self present:request];
                }
            });
        }
        return;
    }
    [self renderLatest];
}

- (void)renderLatest {
    AxrimeCandidateFrame *request = _requested;
    if (_rendering || !request || request == _displayed) {
        return;
    }
    _rendering = YES;
    dispatch_async(_renderQueue, ^{
        @autoreleasepool {
            [request renderWith:self->_renderer];
        }
        dispatch_async(dispatch_get_main_queue(), ^{
            self->_rendering = NO;
            if (self->_requested == request) {
                if (request.image && self->_owner) {
                    [self present:request];
                } else {
                    [self hideFor:self->_owner];
                }
            }
            [self renderLatest];
        });
    });
}

- (void)present:(AxrimeCandidateFrame *)request {
    AxrimeClientSession *owner = _owner;
    if (!owner) {
        [self hideFor:nil];
        return;
    }
    [self preparePanel];
    const NSSize size = NSMakeSize(CGImageGetWidth(request.image) / request.scale,
                                   CGImageGetHeight(request.image) / request.scale);
    const NSRect position = frameNextToCaret(size, _anchor, _visibleFrame);
    const BOOL resized = !NSEqualSizes(_panel.frame.size, size);
    [CATransaction begin];
    [CATransaction setDisableActions:YES];
    if (!NSEqualRects(_panel.frame, position)) {
        [_panel setFrame:position display:NO];
    }
    if (_displayed != request) {
        CALayer *layer = _panel.candidateView.layer;
        layer.contentsScale = request.scale;
        layer.contents = (__bridge id)request.image;
        _panel.candidateView.owner = owner;
        _panel.ignoresMouseEvents = NO;
        _displayed = request;
        if (resized) {
            [_panel invalidateShadow];
        }
    }
    [CATransaction commit];
    if (!_panel.isVisible) {
        [_panel orderFrontRegardless];
    }
}

- (BOOL)clickFor:(AxrimeClientSession *)owner session:(AxrimeSession *)session point:(NSPoint)point {
    return _owner == owner && _displayed && _displayed == _requested &&
        axrime_panel_click(_displayed.hits, session, (float)point.x, (float)point.y);
}

- (void)clearFrame {
    _displayed = nil;
    _panel.candidateView.owner = nil;
    _panel.ignoresMouseEvents = YES;
    [CATransaction begin];
    [CATransaction setDisableActions:YES];
    _panel.candidateView.layer.contents = nil;
    [CATransaction commit];
}

- (void)hideFor:(AxrimeClientSession *)owner {
    if (_owner == owner) {
        _owner = nil;
        _requested = nil;
        if (_displayed) {
            [self clearFrame];
        }
        if (_panel.isVisible) {
            [_panel orderOut:nil];
        }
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

static AxrimeCandidatePresenter *candidatePanel;
static AxrimeModePanel *modePanel;
// The input mode follows the active input source, while composition belongs to each client.
static BOOL englishMode;
static NSString *const germanSourceID = @"im.axrime.inputmethod.AxRime.German";
static NSString *const pinyinSourceID = @"im.axrime.inputmethod.AxRime.Pinyin";
static NSString *const koreanSourceID = @"im.axrime.inputmethod.AxRime.Korean";
static NSString *const japaneseSourceID = @"im.axrime.inputmethod.AxRime.Japanese";

static AxrimeMode modeForSource(NSString *identifier) {
    if ([identifier isEqualToString:pinyinSourceID]) return AxrimeModePinyin;
    if ([identifier isEqualToString:germanSourceID]) return AxrimeModeGerman;
    if ([identifier isEqualToString:koreanSourceID]) return AxrimeModeKorean;
    if ([identifier isEqualToString:japaneseSourceID]) return AxrimeModeJapanese;
    return AxrimeModeUnknown;
}

static NSString *sourceIdentifier(TISInputSourceRef source) {
    return source ? [(__bridge NSString *)TISGetInputSourceProperty(source, kTISPropertyInputSourceID) copy] : nil;
}

@implementation AxrimeClientSession {
    AxrimeSession *_session;
    __weak IMKInputController *_inputController;
    NSString *_markedText;
    NSString *_previousKeyboardLayout;
    AxrimeMode _mode;
    BOOL _sensitive;
    NSEventModifierFlags _modifierFlags;
    NSUInteger _pendingShiftKey;
    id<IMKTextInput> _client;
}

- (instancetype)initWithInputController:(IMKInputController *)controller {
    self = [super init];
    if (self) {
        _inputController = controller;
        _pendingShiftKey = NSNotFound;
        if (!candidatePanel) {
            candidatePanel = [AxrimeCandidatePresenter new];
        }
    }
    return self;
}

- (void)dealloc { axrime_session_free(_session); }

- (void)activate:(id<IMKTextInput>)client {
    if (_client && _client != client) {
        [self deactivate];
    }
    BOOL newClient = _client != client;
    _client = client;
    if (!_session && client) {
        switch (_mode) {
            case AxrimeModeGerman: _session = axrime_session_new_german(); break;
            case AxrimeModeKorean: _session = axrime_session_new_korean(); break;
            case AxrimeModeJapanese: _session = axrime_session_new_japanese(); break;
            case AxrimeModePinyin:
            case AxrimeModeUnknown: _session = axrime_session_new(); break;
        }
        if (_session) {
            axrime_session_set_sensitive(_session, _sensitive);
        }
    }
    if (newClient && _mode != AxrimeModePinyin) {
        [self useModeKeyboard];
    }
}

- (void)deactivate {
    [self finishComposition];
    [self restoreKeyboard];
    _client = nil;
}

- (void)useModeKeyboard {
    if ([(id)_client respondsToSelector:@selector(overrideKeyboardWithKeyboardNamed:)]) {
        TISInputSourceRef layout = TISCopyCurrentASCIICapableKeyboardLayoutInputSource();
        _previousKeyboardLayout = sourceIdentifier(layout);
        if (layout) {
            CFRelease(layout);
        }
        NSString *layoutName = _mode == AxrimeModeGerman
            ? @"com.apple.keylayout.German" : @"com.apple.keylayout.US";
        [_client overrideKeyboardWithKeyboardNamed:layoutName];
    }
}

- (void)restoreKeyboard {
    if (_previousKeyboardLayout) {
        [_client overrideKeyboardWithKeyboardNamed:_previousKeyboardLayout];
        _previousKeyboardLayout = nil;
    }
}

- (void)setMode:(AxrimeMode)mode {
    if (mode == AxrimeModeUnknown || _mode == mode) {
        return;
    }
    id<IMKTextInput> client = _client;
    [self deactivate];
    axrime_session_free(_session);
    _session = NULL;
    _mode = mode;
    [self activate:client];
}

- (void)finishComposition {
    if (_mode != AxrimeModePinyin && _client && _session && !_sensitive && !IsSecureEventInputEnabled() &&
        axrime_session_commit_preedit(_session)) {
        [self updateClient];
    }
    [self cancel];
}

- (void)cancel {
    _pendingShiftKey = NSNotFound;
    _modifierFlags = 0;
    if (_session) {
        axrime_session_reset(_session);
    }
    [candidatePanel hideFor:self];
    [modePanel hideFor:self];
    if (_markedText.length) {
        _markedText = nil;
        [_client setMarkedText:@"" selectionRange:NSMakeRange(0, 0)
              replacementRange:NSMakeRange(NSNotFound, NSNotFound)];
    }
}

- (void)handleModifierChange:(NSEvent *)event {
    const NSUInteger keyCode = event.keyCode;
    const NSEventModifierFlags previousFlags = _modifierFlags;
    _modifierFlags = event.modifierFlags;
    const NSEventModifierFlags changes = (previousFlags ^ _modifierFlags) & NSEventModifierFlagDeviceIndependentFlagsMask;
    const BOOL shiftChanged = (changes & NSEventModifierFlagShift) != 0;
    const BOOL shiftDown = (_modifierFlags & NSEventModifierFlagShift) != 0;
    // Some clients send a zero keycode for modifier events. Only infer an isolated Shift transition.
    const BOOL inferredShift = keyCode == 0 && changes == NSEventModifierFlagShift;
    const BOOL isShift = keyCode == kVK_Shift || keyCode == kVK_RightShift || inferredShift;
    const NSEventModifierFlags otherModifiers = NSEventModifierFlagCommand | NSEventModifierFlagControl |
        NSEventModifierFlagOption | NSEventModifierFlagFunction;
    const BOOL shiftAlone = isShift && !((previousFlags | _modifierFlags) & otherModifiers);
    if (shiftDown && previousFlags == _modifierFlags && _pendingShiftKey == keyCode) {
        return;
    }
    const BOOL tapped = shiftAlone && shiftChanged && !shiftDown && _pendingShiftKey != NSNotFound &&
                        (_pendingShiftKey == keyCode || _pendingShiftKey == 0 || inferredShift);
    _pendingShiftKey = shiftAlone && shiftChanged && shiftDown ? keyCode : NSNotFound;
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
        NSString *mode = englishMode ? @"A" : @"中";
        [modePanel showMode:mode forSession:self anchor:anchor];
    }
}

- (void)updateInputPrivacy {
    const BOOL sensitive = IsSecureEventInputEnabled();
    if (_sensitive != sensitive) {
        [self cancel];
        _sensitive = sensitive;
        axrime_session_set_sensitive(_session, sensitive);
    }
}

- (BOOL)handleEvent:(NSEvent *)event {
    if (!_client || !_session) {
        return NO;
    }
    [self updateInputPrivacy];
    if (event.type == NSEventTypeFlagsChanged) {
        if (_mode == AxrimeModePinyin) {
            [self handleModifierChange:event];
        }
        return NO;
    }
    _modifierFlags = event.modifierFlags;
    // A letter pressed before Shift may be released while Shift is held.
    if (event.type != NSEventTypeKeyUp || !(_modifierFlags & NSEventModifierFlagShift)) {
        _pendingShiftKey = NSNotFound;
    }
    if ((_mode == AxrimeModePinyin ? englishMode : _sensitive) || event.type != NSEventTypeKeyDown) {
        return NO;
    }
    NSEventModifierFlags shortcuts = NSEventModifierFlagCommand | NSEventModifierFlagControl |
                                     NSEventModifierFlagOption;
    if (_mode == AxrimeModePinyin &&
        (event.modifierFlags & (shortcuts | NSEventModifierFlagShift)) == NSEventModifierFlagControl &&
        (event.keyCode == kVK_Delete || event.keyCode == kVK_ForwardDelete) &&
        !_sensitive && axrime_session_has_candidates(_session)) {
        if (!event.isARepeat) {
            axrime_session_delete_candidate(_session);
            [self updateClient];
        }
        return YES;
    }
    if ((event.modifierFlags & shortcuts) ||
        (event.keyCode == kVK_ANSI_KeypadDecimal && !axrime_session_accepts_utility_input(_session, '.'))) {
        return NO;
    }
    NSString *characters = event.characters;
    if (_mode == AxrimeModeGerman && characters.length > 1) {
        characters = characters.precomposedStringWithCanonicalMapping;
    }
    if (characters.length != 1) {
        return NO;
    }
    unichar character = [characters characterAtIndex:0];
    if (_mode == AxrimeModeKorean && (character == '\t' ||
        (character >= NSUpArrowFunctionKey && character <= NSRightArrowFunctionKey) ||
        character == NSHomeFunctionKey || character == NSEndFunctionKey ||
        character == NSPageUpFunctionKey || character == NSPageDownFunctionKey)) {
        [self finishComposition];
        return NO;
    }
    if (_mode == AxrimeModeJapanese && (character == '\t' ||
        character == NSLeftArrowFunctionKey || character == NSRightArrowFunctionKey ||
        character == NSHomeFunctionKey || character == NSEndFunctionKey)) {
        [self finishComposition];
        return NO;
    }
    BOOL keypadDigit = (event.modifierFlags & NSEventModifierFlagNumericPad) &&
                       character >= '0' && character <= '9';
    BOOL handled = keypadDigit ? axrime_session_keypad_digit(_session, (uint8_t)(character - '0'))
                               : axrime_session_key(_session, character);
    if (!handled) {
        return NO;
    }
    [self updateClient];
    return YES;
}

- (void)mouseDownAtIndex:(NSUInteger)index {
    _pendingShiftKey = NSNotFound;
    [modePanel hideFor:self];
    if (_markedText.length && index != NSNotFound) {
        const NSRange marked = [_client markedRange];
        if (marked.location != NSNotFound && !NSLocationInRange(index, marked)) {
            [self finishComposition];
        }
    }
}

- (void)selectAtPoint:(NSPoint)point {
    _pendingShiftKey = NSNotFound;
    if (!_client || !_session) {
        return;
    }
    [self updateInputPrivacy];
    if ([candidatePanel clickFor:self session:_session point:point]) {
        [self updateClient];
    }
}

- (void)updateClient {
    id<IMKTextInput> client = _client;
    const NSRange replace = NSMakeRange(NSNotFound, NSNotFound);
    NSString *commit = stringFromText(axrime_session_commit(_session));
    if (commit.length) {
        _markedText = nil;
        [candidatePanel hideFor:self];
        [client insertText:commit replacementRange:replace];
        axrime_session_finish_selection(_session, IsSecureEventInputEnabled());
    }

    NSString *preedit = stringFromText(axrime_session_preedit(_session));
    if ((_markedText.length || preedit.length) && ![_markedText isEqualToString:preedit]) {
        _markedText = preedit;
        const NSRange range = NSMakeRange(0, preedit.length);
        NSDictionary *style = [_inputController markForStyle:kTSMHiliteSelectedRawText atRange:range];
        NSAttributedString *marked = [[NSAttributedString alloc] initWithString:preedit attributes:style];
        [client setMarkedText:marked selectionRange:NSMakeRange(preedit.length, 0) replacementRange:replace];
    }
    if (!axrime_session_has_candidates(_session)) {
        [candidatePanel hideFor:self];
        return;
    }
    [modePanel hideFor:self];
    NSRect anchor = NSZeroRect;
    [client attributesForCharacterIndex:0 lineHeightRectangle:&anchor];
    [candidatePanel showFor:self session:_session anchor:anchor];
}
@end

@implementation AxrimeInputController {
    AxrimeClientSession *_composition;
}

- (instancetype)initWithServer:(IMKServer *)server delegate:(id)delegate client:(id)client {
    self = [super initWithServer:server delegate:delegate client:client];
    if (self) {
        _composition = [[AxrimeClientSession alloc] initWithInputController:self];
    }
    return self;
}

- (void)deactivateServer:(id)sender {
    [_composition deactivate];
    [super deactivateServer:sender];
}

- (void)activateServer:(id)sender {
    [super activateServer:sender];
    TISInputSourceRef source = TISCopyCurrentKeyboardInputSource();
    NSString *identifier = sourceIdentifier(source);
    if (source) {
        CFRelease(source);
    }
    [_composition setMode:modeForSource(identifier)];
    [_composition activate:sender];
}

- (void)setValue:(id)value forTag:(long)tag client:(id)sender {
    if (tag == kTextServiceInputModePropertyTag && [value isKindOfClass:NSString.class]) {
        [_composition setMode:modeForSource(value)];
    }
    [super setValue:value forTag:tag client:sender];
}

- (void)commitComposition:(id)sender {
    [_composition finishComposition];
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
    [menu addItemWithTitle:NSLocalizedString(@"Redeploy", nil) action:@selector(redeploy:) keyEquivalent:@""];
    return menu;
}

- (void)redeploy:(__unused id)sender {
    axrime_redeploy();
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
