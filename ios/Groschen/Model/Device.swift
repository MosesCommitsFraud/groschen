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
