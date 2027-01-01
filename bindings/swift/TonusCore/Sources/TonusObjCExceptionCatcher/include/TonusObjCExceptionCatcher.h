#import <Foundation/Foundation.h>

NS_ASSUME_NONNULL_BEGIN

/// Executes `block` synchronously inside an Objective-C `@try/@catch` boundary.
/// Returns `YES` on normal completion. If an `NSException` is thrown, populates
/// `outError` with domain `"com.lixiaolai.tonus.objcException"`, code `1`, and
/// userInfo keys `NSLocalizedDescriptionKey`, `"exceptionName"`, and `"exceptionReason"`,
/// then returns `NO`.
BOOL TonusTryCatchObjCException(
    void (NS_NOESCAPE ^block)(void),
    NSError *_Nullable *_Nullable outError
);

NS_ASSUME_NONNULL_END
