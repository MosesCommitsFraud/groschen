import Foundation

/// Launch arguments for screenshots: `-opens taxes` starts with that part open.
enum Launch {
    static func opens(_ part: String) -> Bool {
        #if DEBUG
        UserDefaults.standard.string(forKey: "opens") == part
        #else
        false
        #endif
    }
}
