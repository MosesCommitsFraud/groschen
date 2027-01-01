import GroschenCore
import SwiftUI

struct SettingsScreen: View {
    @Environment(Session.self) private var session
    @Environment(Store.self) private var store
    @AppStorage(AppLock.key) private var isLocked = false
    @State private var devices: [DeviceInfo]?
    @State private var problem: String?
    @State private var connects = false
    @State private var leaves = false

    var body: some View {
        let home = store.home
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                VStack(alignment: .leading, spacing: 0) {
                    ValueRow(label: "Name", text: home.name, action: nil)
                    if !home.company.isEmpty { ValueRow(label: "Firma", text: home.company, action: nil) }
                }

                SectionHead(text: "Geräte")
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(devices ?? [], id: \.id) { device in DeviceRow(device: device) { remove(device) } }
                    if let problem { Text(problem).font(.text(.subheadline)).foregroundStyle(.muted).padding(.horizontal, Metrics.margin - Metrics.edge).padding(.vertical, 12) }
                    ActionRow(title: "Weiteres Gerät verbinden", glyph: .plus) { connects = true }
                }

                VStack(alignment: .leading, spacing: 0) {
                    if let name = AppLock.name {
                        Toggle("Mit \(name) sperren", isOn: $isLocked)
                            .tint(.done)
                            .padding(.horizontal, Metrics.margin - Metrics.edge)
                            .frame(minHeight: 52)
                    }
                    if home.demo {
                        ActionRow(title: "Vorschau beenden", glyph: .leave) { session.endPreview() }
                    } else {
                        ActionRow(title: "Verbindung trennen", glyph: .leave, isDangerous: true) { leaves = true }
                    }
                }
                .padding(.top, 22)
                NavigationLink(value: Route.licences) {
                    Text("Version \(Bundle.main.version)  Lizenzen")
                        .frame(minHeight: 44)
                        .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .font(.text(.footnote))
                .foregroundStyle(.secondary)
                .frame(maxWidth: .infinity)
                .padding(.top, 16)
            }
            .padding(.horizontal, Metrics.edge)
            .padding(.top, 8)
            .padding(.bottom, 24)
        }
        .background(Color.paper)
        .navigationTitle("Einstellungen")
        .navigationBarTitleDisplayMode(.inline)
        .task(id: connects) { await load() }
        .refreshable { await load() }
        .sheet(isPresented: $connects) { NewDeviceSheet() }
        .modifier(LeaveDialog(isPresented: $leaves))
        .onAppear {
            #if DEBUG
            if UserDefaults.standard.bool(forKey: "new") { connects = true }
            #endif
        }
    }

    private func load() async {
        do {
            devices = try await store.core.devices()
            problem = nil
        } catch {
            problem = message(of: error)
        }
    }

    private func remove(_ device: DeviceInfo) {
        Task {
            do { try await store.core.removeDevice(id: device.id) } catch { store.failure = message(of: error) }
            await load()
        }
    }
}

private struct ActionRow: View {
    let title: String
    let glyph: Glyph
    var isDangerous = false
    let action: () -> Void
    @ScaledMetric(relativeTo: .body) private var column = 30

    var body: some View {
        Button(action: action) {
            HStack(spacing: 12) {
                glyph.image.frame(width: column).accessibilityHidden(true)
                Text(title).fontWeight(.semibold)
            }
            .foregroundStyle(isDangerous ? Color.danger : .actionText)
            .padding(.horizontal, Metrics.margin - Metrics.edge)
            .frame(maxWidth: .infinity, minHeight: 52, alignment: .leading)
            .contentShape(.rect)
        }
        .buttonStyle(.pressed)
    }
}

private struct DeviceRow: View {
    let device: DeviceInfo
    let remove: () -> Void
    /// Room for the wider of the two symbols.
    @ScaledMetric(relativeTo: .body) private var column = 30

    var body: some View {
        HStack(spacing: 12) {
            (device.isPhone ? Glyph.phoneDevice : .desktop).image.frame(width: column).foregroundStyle(.secondary).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 3) {
                Text(device.name)
                Text(device.this ? "Dieses Gerät" : "Zuletzt \(formatDay(seconds: device.seen))").font(.text(.subheadline)).foregroundStyle(.secondary)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            if !device.this {
                Menu {
                    Button("Entfernen", glyph: .trash, role: .destructive) { remove() }
                } label: {
                    Glyph.more.image.frame(width: 44, height: 44, alignment: .trailing).contentShape(.rect)
                }
                .padding(.vertical, -6)
                .accessibilityLabel("Mehr zu \(device.name)")
            }
        }
        .padding(.vertical, 9)
        .padding(.horizontal, Metrics.margin - Metrics.edge)
    }
}

/// A code for one more device, new as soon as it has run out.
private struct NewDeviceSheet: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(Store.self) private var store
    @State private var code: PairingCode?
    @State private var problem: String?

    var body: some View {
        NavigationStack {
            FullPage {
                VStack(spacing: 22) {
                    if let code, let picture = QRCode.picture(code.link) {
                        Image(uiImage: picture)
                            .interpolation(.none)
                            .resizable()
                            .scaledToFit()
                            .frame(maxWidth: 240)
                            .padding(18)
                            .background(.white, in: .rect(cornerRadius: Metrics.key))
                            .accessibilityLabel("QR-Code zum Verbinden")
                        Text("Mit Groschen auf dem anderen Gerät scannen.").foregroundStyle(.secondary).multilineTextAlignment(.center)
                        ShareLink(item: code.text) { Text("Code teilen").frame(minWidth: 44, minHeight: 44).contentShape(.rect) }.fontWeight(.medium)
                    } else if let problem {
                        Text(problem).foregroundStyle(.secondary).multilineTextAlignment(.center)
                    } else {
                        ProgressView()
                    }
                }
                .padding(Metrics.margin)
            }
            .navigationTitle("Gerät verbinden")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Schließen", glyph: .close, role: .cancel) { dismiss() } }
            }
        }
        .calmSheet([.medium, .large])
        .task {
            while !Task.isCancelled {
                do {
                    let new = try await store.core.newCode()
                    (code, problem) = (new, nil)
                    try? await Task.sleep(for: .seconds(max(30, Double(new.seconds) - 20)))
                } catch {
                    (code, problem) = (nil, message(of: error))
                    try? await Task.sleep(for: .seconds(5))
                }
            }
        }
    }
}
