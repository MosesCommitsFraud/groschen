import Darwin
import Foundation
import GroschenScan

/// Virtual Macs, such as those of the CI, have no hardware for text recognition and may read nothing at all. Only there
/// the tests go without it; on a real Mac a page without text is a mistake.
public enum Reading {
    public static let isPossible: Bool = {
        guard isVirtual else { return true }
        print("Virtual machine: recognised text is not checked")
        return false
    }()

    private static var isVirtual: Bool {
        var (value, size) = (Int32(0), MemoryLayout<Int32>.size)
        return sysctlbyname("kern.hv_vmm_present", &value, &size, nil, 0) == 0 && value != 0
    }
}
