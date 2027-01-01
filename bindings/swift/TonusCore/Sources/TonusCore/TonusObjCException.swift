import Foundation
import TonusObjCExceptionCatcher

public struct TonusObjCExceptionError: Error, Sendable, Equatable, LocalizedError {
    public let name: String
    public let reason: String

    public init(name: String, reason: String) {
        self.name = name
        self.reason = reason
    }

    public var errorDescription: String? {
        reason.isEmpty ? name : "\(name): \(reason)"
    }
}

/// Executes `body` inside an Objective-C `@try/@catch` boundary, converting any
/// raised `NSException` into a typed `TonusObjCExceptionError`.
///
/// Do NOT call this from CoreAudio real-time render callbacks; use it on setup,
/// teardown, route-change, and non-RT tap-queue paths.
public func tonusTryObjC(_ body: () -> Void) throws {
    var objcError: NSError?
    let ok = TonusTryCatchObjCException(body, &objcError)
    if !ok {
        let info = objcError?.userInfo
        let name = (info?["exceptionName"] as? String) ?? "NSException"
        let reason = (info?["exceptionReason"] as? String)
            ?? objcError?.localizedDescription
            ?? "Unknown Objective-C exception"
        throw TonusObjCExceptionError(name: name, reason: reason)
    }
}
