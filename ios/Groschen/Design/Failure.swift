import UIKit

/// An alert over whatever is open. One of SwiftUI would belong to a page, and stay away while that page has a sheet.
enum Failure {
    static func show(_ text: String) async {
        for _ in 0..<20 {
            let windows = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.keyWindow }
            guard var top = windows.first?.rootViewController else { return }
            while let next = top.presentedViewController { top = next }
            if !top.isBeingDismissed, !top.isBeingPresented, !(top is UIAlertController) {
                let alert = UIAlertController(title: "Das hat nicht geklappt", message: text, preferredStyle: .alert)
                alert.addAction(UIAlertAction(title: "OK", style: .cancel))
                top.present(alert, animated: true)
                return
            }
            // a sheet is on its way in or out
            try? await Task.sleep(for: .milliseconds(200))
        }
    }
}
