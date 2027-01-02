import SwiftUI

/// An icon of Phosphor, as a symbol in Assets.xcassets/Icons: it takes its size from the type around it.
/// After adding one here, run ios/scripts/icons.py.
nonisolated enum Glyph: String, CaseIterable, Sendable {
    // moving about
    case back = "caret-left"
    case close = "x"
    case clear = "x-circle"
    case more = "dots-three"
    case choose = "caret-up-down"
    case check
    case done = "check-circle"
    case send = "arrow-up"
    case erase = "backspace"
    case search = "magnifying-glass"
    case forward = "caret-right"
    case calendar = "calendar-dots"

    // adding and changing
    case plus
    case camera
    case file = "folder-simple"
    case microphone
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

    // things
    case receipt
    case document = "file-text"
    case paper = "file"
    case suitcase = "suitcase-rolling"
    case gear
    case place = "map-pin"
    case merchant = "storefront"
    case card = "credit-card"
    case cash = "money"
    case bank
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
    case leave = "sign-out"
    case storage = "hard-drives"
    case reader = "cpu"
    case categories = "shapes"
    case lock = "shield-check"
    case preview = "eye"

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
    case plane = "airplane"
    case car = "car-simple"
    case taxi
    case bus
    case bicycle
    case boat
    case truck
    case ticket
    case gift
    case flower
    case cake
    case wine
    case bag = "shopping-bag"
    case basket = "shopping-cart"
    case book = "book-open"
    case newspaper
    case wrench
    case hammer
    case brush = "paint-brush"
    case shirt = "t-shirt"
    case washing = "washing-machine"
    case health = "first-aid-kit"
    case heart
    case house
    case buildings
    case globe
    case megaphone
    case printer
    case monitor
    case headset
    case idea = "lightbulb"
    case plugs
    case key
    case star
    case trophy
    case music = "music-notes"
    case baby
    case dog
    case leaf
    case badge = "identification-card"
    case scales

    var image: Image { Image(rawValue) }
    /// Filled, as it lies on a coin. Only those in ios/Icons/fill have this.
    var solid: Image { Image("\(rawValue)-fill") }

    /// What stands for a category: the name of its icon, as the core has it. One that only a newer version knows gets the tag.
    static func category(_ icon: String) -> Glyph { Glyph(rawValue: icon) ?? .tag }

    /// What a category of one's own can have, in the order in which they are offered, and what VoiceOver calls it. All of
    /// them are in ios/Icons/fill.
    static let forCategories: [(glyph: Glyph, name: String)] = [
        (.ride, "Zug"), (.plane, "Flugzeug"), (.car, "Auto"), (.taxi, "Taxi"),
        (.bus, "Bus"), (.bicycle, "Fahrrad"), (.boat, "Schiff"), (.truck, "Lastwagen"),
        (.bed, "Bett"), (.suitcase, "Koffer"), (.ticket, "Eintrittskarte"), (.globe, "Weltkugel"),
        (.fuel, "Zapfsäule"), (.parking, "Parkplatz"), (.house, "Haus"), (.buildings, "Gebäude"),
        (.meal, "Besteck"), (.food, "Tasse"), (.wine, "Weinglas"), (.cake, "Torte"),
        (.basket, "Einkaufswagen"), (.bag, "Einkaufstasche"), (.merchant, "Laden"), (.gift, "Geschenk"),
        (.office, "Paket"), (.tech, "Laptop"), (.monitor, "Bildschirm"), (.printer, "Drucker"),
        (.headset, "Headset"), (.camera, "Kamera"), (.phone, "Telefon"), (.post, "Brief"),
        (.book, "Buch"), (.newspaper, "Zeitung"), (.learning, "Doktorhut"), (.idea, "Glühbirne"),
        (.megaphone, "Megafon"), (.guests, "Personen"), (.project, "Aktentasche"), (.badge, "Ausweis"),
        (.wrench, "Schraubenschlüssel"), (.hammer, "Hammer"), (.brush, "Pinsel"), (.plugs, "Stecker"),
        (.key, "Schlüssel"), (.shirt, "T-Shirt"), (.washing, "Waschmaschine"), (.leaf, "Blatt"),
        (.health, "Verbandskasten"), (.heart, "Herz"), (.baby, "Baby"), (.dog, "Hund"),
        (.flower, "Blume"), (.music, "Noten"), (.trophy, "Pokal"), (.star, "Stern"),
        (.cash, "Geldschein"), (.bank, "Bank"), (.percent, "Prozent"), (.tip, "Hand mit Münzen"),
        (.scales, "Waage"), (.receipt, "Beleg"), (.tag, "Etikett"),
    ]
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
