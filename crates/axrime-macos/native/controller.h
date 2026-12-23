#import <InputMethodKit/InputMethodKit.h>

@interface AxrimeInputController : IMKInputController
@end

@interface AxrimeClientSession : NSObject
- (instancetype)initWithInputController:(IMKInputController *)controller;
- (void)activate:(id<IMKTextInput>)client;
- (void)deactivate;
- (void)cancel;
- (BOOL)handleEvent:(NSEvent *)event;
- (void)mouseDownAtIndex:(NSUInteger)index;
- (void)selectAtPoint:(NSPoint)point;
@end
