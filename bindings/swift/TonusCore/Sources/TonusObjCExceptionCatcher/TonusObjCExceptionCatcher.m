#import "TonusObjCExceptionCatcher.h"

BOOL TonusTryCatchObjCException(
    void (NS_NOESCAPE ^block)(void),
    NSError *_Nullable *_Nullable outError
) {
    @try {
        block();
        return YES;
    } @catch (NSException *exception) {
        if (outError != NULL) {
            NSString *name = exception.name ?: @"NSException";
            NSString *reason = exception.reason ?: @"Unknown Objective-C exception";
            NSString *description = [NSString stringWithFormat:@"%@: %@", name, reason];
            *outError = [NSError errorWithDomain:@"com.lixiaolai.tonus.objcException"
                                            code:1
                                        userInfo:@{
                                            NSLocalizedDescriptionKey: description,
                                            @"exceptionName": name,
                                            @"exceptionReason": reason,
                                        }];
        }
        return NO;
    }
}
