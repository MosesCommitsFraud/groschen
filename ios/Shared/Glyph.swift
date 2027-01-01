import SwiftUI

/// An icon of Phosphor, as a symbol in Assets.xcassets/Icons: it takes its size from the type around it.
/// After adding one here, run ios/scripts/icons.py.
nonisolated enum Glyph: String, CaseIterable, Sendable {
    // moving about
    case back = "caret-left"
    case forward = "caret-right"
    case close = "x"
    case clear = "x-circle"
    case more = "dots-three"
    case choose = "caret-up-down"
    case check
    case done = "check-circle"
    case send = "arrow-up"
    case erase = "backspace"
    case search = "magnifying-glass"

    // adding and changing
    case plus
    case camera
    case file = "folder-simple"
    case microphone
    case byHand = "note-pencil"
    case pencil = "pencil-simple"
    case trash
    case share = "export"
    case again = "arrow-clockwise"
    case undo = "arrow-counter-clockwise"
    case history = "clock-counter-clockwise"
    case crop
    case pictures = "images"
    case stop
    case light = "flashlight"
    case amount = "numpad"

    // things
    case receipt
    case document = "file-text"
    case paper = "file"
    case suitcase = "suitcase-rolling"
    case gear
    case place = "map-pin"
    case calendar = "calendar-blank"
    case clock
    case merchant = "storefront"
    case card = "credit-card"
    case cash = "money"
    case bank
    case person = "user"
    case percent
    case tip = "hand-coins"
    case euro = "currency-eur"
    case guests = "users"
    case project = "briefcase"
    case number = "hash"
    case occasion = "chat-circle-text"
    case tag
    case phoneDevice = "device-mobile"
    case desktop
    case qrCode = "qr-code"
    case lock
    case info
    case leave = "sign-out"

    // what is the matter
    case warning
    case attention = "warning-circle"
    case question
    case waiting = "hourglass-medium"
    case offline = "cloud-slash"
    case unsent = "cloud-arrow-up"
    case checked = "seal-check"
    case refunded = "coins"

    // categories
    case ride = "train-simple"
    case bed
    case meal = "fork-knife"
    case food = "coffee"
    case fuel = "gas-pump"
    case parking = "letter-circle-p"
    case office = "package"
    case tech = "laptop"
    case post = "envelope-simple"
    case phone
    case learning = "graduation-cap"

    var image: Image { Image(rawValue) }
    /// Filled, as it lies on a coin. Only those in ios/Icons/fill have this.
    var solid: Image { Image("\(rawValue)-fill") }

    /// What stands for a category; those an admin has added get the tag.
    static func category(_ id: String) -> Glyph {
        switch id {
        case "fahrt": .ride
        case "uebernachtung": .bed
        case "bewirtung": .meal
        case "verpflegung": .food
        case "tanken": .fuel
        case "parken": .parking
        case "buero": .office
        case "technik": .tech
        case "porto": .post
        case "telefon": .phone
        case "weiterbildung": .learning
        case "": .receipt
        default: .tag
        }
    }
}

/// A page with nothing to show, and why.
struct NothingHere: View {
    let text: String
    let glyph: Glyph
    var detail = ""

    var body: some View {
        ContentUnavailableView { Label(text, glyph: glyph) } description: { if !detail.isEmpty { Text(detail) } }
    }
}

extension Label where Title == Text, Icon == Image {
    init(_ title: String, glyph: Glyph) {
        self.init { Text(title) } icon: { glyph.image }
    }
}

extension Button where Label == SwiftUI.Label<Text, Image> {
    init(_ title: String, glyph: Glyph, role: ButtonRole? = nil, action: @escaping @MainActor () -> Void) {
        self.init(role: role, action: action) { SwiftUI.Label(title, glyph: glyph) }
    }
}

extension Menu where Label == SwiftUI.Label<Text, Image> {
    init(_ title: String, glyph: Glyph, @ViewBuilder content: () -> Content) {
        self.init(content: content) { SwiftUI.Label(title, glyph: glyph) }
    }
}
