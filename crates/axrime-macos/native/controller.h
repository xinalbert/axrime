#import <InputMethodKit/InputMethodKit.h>

typedef NS_ENUM(NSInteger, AxrimeMode) {
    AxrimeModeUnknown = -1,
    AxrimeModePinyin,
    AxrimeModeGerman,
    AxrimeModeKorean,
    AxrimeModeJapanese,
};

@interface AxrimeInputController : IMKInputController
@end

@interface AxrimeClientSession : NSObject
- (instancetype)initWithInputController:(IMKInputController *)controller;
- (void)activate:(id<IMKTextInput>)client;
- (void)setMode:(AxrimeMode)mode;
- (void)deactivate;
- (void)cancel;
- (void)finishComposition;
- (BOOL)handleEvent:(NSEvent *)event;
- (void)mouseDownAtIndex:(NSUInteger)index;
- (void)selectAtPoint:(NSPoint)point;
@end
