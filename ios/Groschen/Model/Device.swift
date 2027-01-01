import Network
import UIKit

/// iOS gives apps only "iPhone" as the name, so the model helps to tell two of them apart.
var deviceName: String {
    let name = UIDevice.current.name
    guard name == "iPhone" else { return name }
    var info = utsname()
    uname(&info)
    let model = withUnsafeBytes(of: &info.machine) { String(decoding: $0.prefix { $0 != 0 }, as: UTF8.self) }
    return model.hasPrefix("iPhone") ? "iPhone (\(model.dropFirst(6).replacing(",", with: ".")))" : name
}

/// Every change of the way out: another Wi-Fi, mobile data, or a VPN.
enum Network {
    static func changes() -> AsyncStream<Void> {
        AsyncStream { pass in
            let monitor = NWPathMonitor()
            monitor.pathUpdateHandler = { _ in pass.yield() }
            pass.onTermination = { _ in monitor.cancel() }
            monitor.start(queue: .global(qos: .utility))
        }
    }
}

extension Bundle {
    var version: String {
        let value = { self.object(forInfoDictionaryKey: $0) as? String ?? "" }
        return "\(value("CFBundleShortVersionString")) (\(value("CFBundleVersion")))"
    }
}
