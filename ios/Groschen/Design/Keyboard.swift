import UIKit

enum Keyboard {
    /// Whichever field has the keyboard gives it back.
    static func close() {
        UIApplication.shared.sendAction(#selector(UIResponder.resignFirstResponder), to: nil, from: nil, for: nil)
    }
}
