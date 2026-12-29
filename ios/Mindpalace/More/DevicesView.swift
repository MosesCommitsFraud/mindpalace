import CoreImage.CIFilterBuiltins
import SwiftUI
import UniformTypeIdentifiers

/// Says in words how the exchange with the other devices stands.
struct SyncText {
    let sync: SyncInfo

    var short: LocalizedStringResource? {
        switch sync.status {
        case .off: nil
        case .waitingForApproval: "Wartet"
        case .connecting: "Verbindet"
        case .current: "Aktuell"
        case .offline: "Offline"
        case .lost: "Getrennt"
        case .askAboutLoss: "Rückfrage"
        }
    }

    var long: LocalizedStringResource {
        switch sync.status {
        case .off: "Nicht gekoppelt"
        case .waitingForApproval: "Bestätige dieses iPhone jetzt auf dem Gerät, das den Code gezeigt hat."
        case .connecting: "Verbindung wird aufgebaut"
        case .current: "Alles abgeglichen"
        case .offline(let reason): "\(reason)"
        case .lost(let reason): "\(reason)"
        case .askAboutLoss(let gone, let total): "Hier fehlen \(gone) von \(total) Einträgen. Sollen sie auch auf den anderen Geräten gelöscht werden?"
        }
    }
}

struct DevicesView: View {
    @Environment(PalaceStore.self) private var store
    @State private var pairing = false
    @State private var recoveryKey: ShownKey?

    var body: some View {
        List {
            if store.sync.isPaired {
                StatusSection(sync: store.sync)
                // a device that has just joined first gets to know who it belongs to
                if store.me != nil || store.sync.status == .current {
                    MeSection(me: store.me, people: store.people)
                }
                if !store.sync.devices.isEmpty {
                    DeviceSection(devices: store.sync.devices)
                }
                KeySection(isConnected: store.sync.status == .current) { recoveryKey = $0 }
                LeaveSection()
            } else {
                EmptyPlace(icon: "macbook.and.iphone", title: "Mehrere Geräte", text: "Dieses iPhone funktioniert für sich allein. Mit einem eigenen Gateway gleicht es sich mit deinen anderen Geräten ab. Lesen können deine Einträge nur die Geräte, das Gateway nicht.") {
                    Button("Code eingeben") { pairing = true }
                        .buttonStyle(PlateButton(filled: true))
                    Text("Den Code zeigt das Gateway als Einladung oder ein schon gekoppeltes Gerät.")
                        .font(.ui(.footnote))
                        .foregroundStyle(.inkMuted)
                }
                .bareRow()
            }
        }
        .palaceList()
        .navigationTitle("Geräte")
        .navigationBarTitleDisplayMode(.inline)
        .sheet(isPresented: $pairing) {
            PairView { key in recoveryKey = key.map { ShownKey(text: $0, isNew: true) } }
        }
        .sheet(item: $recoveryKey) { RecoveryKeyView(key: $0) }
    }
}

private struct StatusSection: View {
    @Environment(PalaceStore.self) private var store
    let sync: SyncInfo

    private var isBad: Bool {
        switch sync.status {
        case .lost, .askAboutLoss: true
        default: false
        }
    }

    var body: some View {
        Section {
            VStack(alignment: .leading, spacing: 10) {
                Text(SyncText(sync: sync).long)
                    .font(.ui(.body, weight: .medium))
                    .foregroundStyle(isBad ? .danger : .ink)
                switch sync.status {
                case .askAboutLoss:
                    HStack {
                        Button("Zurückholen") { store.answerLoss(passOn: false) }
                            .buttonStyle(PlateButton(filled: true))
                        Button("Überall löschen") { store.answerLoss(passOn: true) }
                            .buttonStyle(PlateButton(filled: false))
                    }
                case .waitingForApproval, .lost:
                    Button("Kopplung beenden") { Task { await store.unpair(everywhere: false) } }
                        .buttonStyle(PlateButton(filled: false))
                case .offline:
                    Button("Jetzt versuchen") { Task { await store.syncNow() } }
                        .buttonStyle(PlateButton(filled: false))
                default:
                    EmptyView()
                }
            }
            .padding(.vertical, 4)
            if let last = sync.lastSync {
                LabeledContent("Letzter Abgleich") { Text(last, format: .relative(presentation: .named)) }
            }
            if sync.pending > 0 {
                LabeledContent("Noch zu senden") { Text(sync.pending, format: .number).monospacedDigit() }
            }
            if let direct = sync.direct {
                LabeledContent("Verbindung") { Text(direct ? "Direkt" : "Über ein Relay") }
            }
        } header: {
            GroupHeader(title: "Abgleich")
        }
        .plateRow()
    }
}

/// Who the devices belong to. The operator of the gateway sees this name beside them.
private struct MeSection: View {
    @Environment(PalaceStore.self) private var store
    let me: Person?
    let people: [Person]
    @State private var editing: PersonDraft?

    var body: some View {
        Section {
            Group {
                if let me {
                    Button { editing = PersonDraft(me) } label: {
                        HStack(spacing: 12) {
                            PersonTag(code: me.id, style: .footnote)
                            Text(verbatim: me.name)
                            Spacer()
                            Text("Bearbeiten").foregroundStyle(.inkMuted)
                        }
                        .contentShape(.rect)
                    }
                } else if people.isEmpty {
                    Button("Namen festlegen") { editing = PersonDraft(isMe: true) }
                } else {
                    Menu("Namen festlegen") {
                        ForEach(people) { person in
                            Button { choose(person) } label: { Text(verbatim: person.name.isEmpty ? person.id : person.name) }
                        }
                        Divider()
                        Button("Neue Person", systemImage: "plus") { editing = PersonDraft(isMe: true) }
                    }
                }
            }
            .sheet(item: $editing) { PersonEditor(draft: $0) }
        } header: {
            GroupHeader(title: "Das bin ich")
        } footer: {
            GroupFooter(text: me == nil ? "Unter diesem Namen sieht dich, wer das Gateway betreibt. Ohne Namen stehen dort nur deine Geräte." : "Unter diesem Namen sieht dich, wer das Gateway betreibt.")
        }
        .plateRow()
    }

    private func choose(_ person: Person) {
        var me = person
        me.isMe = true
        // the code stays the same, which is all that saving can refuse
        try? store.savePerson(person.id, me)
    }
}

private struct DeviceSection: View {
    let devices: [Device]
    @State private var adding = false

    var body: some View {
        Section {
            ForEach(devices) { device in
                DeviceRow(device: device)
            }
            // sheets and dialogs belong to a row: on a section, every row would get its own
            Button("Gerät hinzufügen", systemImage: "plus") { adding = true }
                .sheet(isPresented: $adding) { NewDeviceView() }
        } header: {
            GroupHeader(title: "Geräte", count: devices.count)
        }
        .plateRow()
    }
}

private struct DeviceRow: View {
    @Environment(PalaceStore.self) private var store
    let device: Device
    @State private var removing = false

    var body: some View {
        HStack {
            VStack(alignment: .leading, spacing: 3) {
                Text(verbatim: device.name)
                if device.waiting {
                    Text("Möchte sich koppeln").foregroundStyle(.danger).font(.ui(.footnote))
                } else if device.isThis {
                    Text("Dieses iPhone").foregroundStyle(.inkMuted).font(.ui(.footnote))
                } else if let seen = device.seen {
                    Text("Zuletzt \(seen.formatted(.relative(presentation: .named)))").foregroundStyle(.inkMuted).font(.ui(.footnote))
                }
            }
            Spacer()
            if device.waiting {
                Button("Koppeln") { Task { await store.decide(device.id, accept: true) } }
                    .buttonStyle(PlateButton(filled: true))
            } else if !device.isThis {
                Button("„\(device.name)“ entfernen", systemImage: "minus.circle", role: .destructive) { removing = true }
                    .labelStyle(.iconOnly)
                    .buttonStyle(.borderless)
                    .foregroundStyle(.danger)
            }
        }
        .confirmationDialog("„\(device.name)“ entfernen?", isPresented: $removing, titleVisibility: .visible) {
            Button("Entfernen", role: .destructive) { Task { await store.remove(device.id) } }
        } message: {
            Text("Es gleicht sich nicht mehr ab. Was schon darauf liegt, bleibt dort. Ist es verloren gegangen, erneuere danach auch den Schlüssel.")
        }
    }
}

/// Shows a code for one more device, as QR code and as text for a PC without a camera.
private struct NewDeviceView: View {
    @Environment(PalaceStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @State private var code: String?
    @State private var until = Date.now
    @State private var problem: String?
    /// The devices already there when the code was shown.
    @State private var known: Set<Device.ID> = []

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(spacing: 18) {
                    if let code {
                        QRCode(text: code)
                            .frame(width: 260, height: 260)
                        Text("Öffne auf dem anderen Gerät „Geräte“ und lies den Code ein. Danach fragt dieses iPhone, ob es dazukommen darf.")
                        Text("Gültig bis \(until.formatted(date: .omitted, time: .shortened)). Der Code enthält deinen Schlüssel: Zeig ihn niemandem und schick ihn nicht per Mail.")
                            .font(.ui(.footnote))
                            .foregroundStyle(.inkMuted)
                        Button("Als Text kopieren", systemImage: "doc.on.doc") {
                            // stays on this device and disappears with the code
                            UIPasteboard.general.setItems([[UTType.plainText.identifier: code]], options: [.localOnly: true, .expirationDate: until])
                        }
                        .buttonStyle(PlateButton(filled: false))
                    } else if let problem {
                        Text(verbatim: problem).foregroundStyle(.danger)
                        Button("Nochmal versuchen") { Task { await load() } }
                            .buttonStyle(PlateButton(filled: true))
                    } else {
                        WorkingDots().padding(60)
                    }
                }
                .multilineTextAlignment(.center)
                .padding(24)
                .frame(maxWidth: .infinity)
            }
            .background { Backdrop() }
            .navigationTitle("Gerät hinzufügen")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Schließen", systemImage: "xmark", role: .cancel) { dismiss() }
                }
            }
        }
        .paper()
        .task { await load() }
        // the question for the new device appears behind this sheet
        .onChange(of: store.sync.devices) { _, devices in
            if devices.contains(where: { $0.waiting && !known.contains($0.id) }) { dismiss() }
        }
    }

    private func load() async {
        problem = nil
        known = Set(store.sync.devices.map(\.id))
        do {
            (code, until) = try await store.newDeviceCode()
        } catch {
            problem = message(of: error)
        }
    }
}

private struct QRCode: View {
    let text: String

    private var image: CGImage? {
        let filter = CIFilter.qrCodeGenerator()
        filter.message = Data(text.utf8)
        filter.correctionLevel = "L"
        return filter.outputImage.flatMap { CIContext().createCGImage($0, from: $0.extent) }
    }

    var body: some View {
        if let image {
            Image(decorative: image, scale: 1)
                .interpolation(.none)
                .resizable()
                .scaledToFit()
                .padding(14)
                // scanners need dark on light, also in dark mode
                .background(.white, in: .rect(cornerRadius: 20))
                .accessibilityLabel("QR-Code zum Koppeln")
        }
    }
}

private struct ShownKey: Identifiable {
    let text: String
    let isNew: Bool
    var id: String { text }
}

private struct KeySection: View {
    @Environment(PalaceStore.self) private var store
    let isConnected: Bool
    let show: (ShownKey) -> Void
    @State private var renewing = false

    var body: some View {
        Section {
            Button("Wiederherstellungsschlüssel zeigen", systemImage: "key") {
                if let text = store.recoveryKey { show(ShownKey(text: text, isNew: false)) }
            }
            Button("Schlüssel erneuern", systemImage: "arrow.triangle.2.circlepath") { renewing = true }
                .disabled(!isConnected)
                .confirmationDialog("Schlüssel erneuern?", isPresented: $renewing, titleVisibility: .visible) {
                    Button("Erneuern", role: .destructive) {
                        Task {
                            await store.attempt { if let text = try await store.renewKey() { show(ShownKey(text: text, isNew: true)) } }
                        }
                    }
                } message: {
                    Text("Alle anderen Geräte werden getrennt und müssen neu gekoppelt werden. Der alte Wiederherstellungsschlüssel gilt nicht mehr.")
                }
        } header: {
            GroupHeader(title: "Schlüssel")
        } footer: {
            GroupFooter(text: "Erneuere den Schlüssel, wenn ein gekoppeltes Gerät verloren gegangen ist. Alle anderen Geräte koppelst du danach neu.")
        }
        .plateRow()
    }
}

private struct RecoveryKeyView: View {
    @Environment(\.dismiss) private var dismiss
    let key: ShownKey

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 18) {
                    Text(key.isNew ? "Schreib dir diesen Schlüssel auf" : "Dein Wiederherstellungsschlüssel")
                        .font(.ui(.title2, weight: .semibold))
                    Text("Verlierst du alle Geräte, holst du deine Einträge nur mit ihm vom Gateway zurück. Niemand sonst kennt ihn, auch das Gateway nicht. Bewahre ihn auf wie ein Passwort.")
                        .foregroundStyle(.inkMuted)
                    Text(verbatim: key.text)
                        .font(.mono(.body, weight: .medium))
                        .lineSpacing(8)
                        .textSelection(.enabled)
                        .padding(18)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(Color.plate, in: .rect(cornerRadius: 26))
                        .privacySensitive()
                    ShareLink("In einem Passwortmanager sichern", item: key.text)
                        .buttonStyle(PlateButton(filled: false))
                }
                .padding(24)
            }
            .background { Backdrop() }
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Fertig", systemImage: "checkmark") { dismiss() }
                }
            }
        }
        .paper()
        .interactiveDismissDisabled(key.isNew)
    }
}

private struct LeaveSection: View {
    @Environment(PalaceStore.self) private var store
    @State private var leaving = false
    @State private var deleting = false

    var body: some View {
        Section {
            Button("Dieses iPhone trennen", systemImage: "iphone.slash") { leaving = true }
                .confirmationDialog("Dieses iPhone trennen?", isPresented: $leaving, titleVisibility: .visible) {
                    Button("Trennen", role: .destructive) { Task { await store.unpair(everywhere: false) } }
                } message: {
                    Text("Deine Einträge bleiben auf diesem iPhone. Ist es das letzte Gerät, kommst du nur mit dem Wiederherstellungsschlüssel wieder an die Daten im Gateway.")
                }
            Button("Alles am Gateway löschen", systemImage: "trash", role: .destructive) { deleting = true }
                .confirmationDialog("Alles am Gateway löschen?", isPresented: $deleting, titleVisibility: .visible) {
                    Button("Endgültig löschen", role: .destructive) { Task { await store.unpair(everywhere: true) } }
                } message: {
                    Text("Die Daten am Gateway verschwinden und alle Geräte werden getrennt. Was auf den Geräten liegt, bleibt dort. Das lässt sich nicht rückgängig machen.")
                }
        }
        .plateRow()
    }
}
