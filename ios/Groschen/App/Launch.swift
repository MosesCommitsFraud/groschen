import Foundation

/// Launch arguments for tests and screenshots.
enum Launch {
    /// `-otherServer YES`: as if this iPhone had been removed from its server.
    static var isRemoved: Bool {
        #if DEBUG
        UserDefaults.standard.bool(forKey: "otherServer")
        #else
        false
        #endif
    }

    /// `-opens taxes` starts with that part open.
    static func opens(_ part: String) -> Bool {
        #if DEBUG
        UserDefaults.standard.string(forKey: "opens") == part
        #else
        false
        #endif
    }
}
