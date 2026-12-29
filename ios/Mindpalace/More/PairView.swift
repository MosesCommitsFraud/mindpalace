import SwiftUI
import VisionKit

/// Takes the code of the gateway or of another device: scanned, pasted or typed.
struct PairView: View {
    private enum Before: CaseIterable, Identifiable {
        case nothing, otherDevice, lost

        var id: Self { self }

        var label: LocalizedStringResource {
            switch self {
            case .nothing: "Nein, ich fange neu an"
            case .otherDevice: "Ja, auf einem anderen Gerät"
            case .lost: "Ja, aber ich habe kein Gerät mehr"
            }
        }
    }

    @Environment(PalaceStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @State private var code = ""
    @State private var name = UIDevice.current.name
    @State private var recovery = ""
    /// Only asked for an invitation: it starts a palace of its own, a device code joins an existing one.
    @State private var before: Before?
    @State private var scanning = false
    @State private var working = false
    @State private var problem: String?
    /// The recovery key when this is the first device of a new palace.
    let done: (String?) -> Void

    var body: some View {
        let joins = store.readCode(code)
        NavigationStack {
            Form {
                Section {
                    if DataScannerViewController.isSupported {
                        Button("QR-Code scannen", systemImage: "qrcode.viewfinder") { scanning = true }
                    }
                    TextField("Code, beginnt mit MP1-", text: $code, axis: .vertical)
                        .font(.mono(.subheadline))
                        .lineLimit(1...5)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                    PasteButton(payloadType: String.self) { texts in
                        Task { @MainActor in code = texts.first ?? "" }
                    }
                    .buttonBorderShape(.capsule)
                } footer: {
                    CodeHint(isEmpty: code.isEmpty, joins: joins)
                }
                .plateRow()
                Section {
                    TextField("Name dieses iPhones", text: $name)
                } footer: {
                    GroupFooter(text: "So heißt es in der Geräteliste. Auch der Betreiber des Gateways sieht den Namen.")
                }
                .plateRow()
                if joins == false {
                    Section {
                        ForEach(Before.allCases) { choice in
                            Button { before = choice } label: {
                                HStack {
                                    Text(choice.label)
                                    Spacer()
                                    Image(systemName: "checkmark").fontWeight(.semibold).opacity(before == choice ? 1 : 0).accessibilityHidden(true)
                                }
                                .contentShape(.rect)
                            }
                            .buttonStyle(.plain)
                            .accessibilityAddTraits(before == choice ? .isSelected : [])
                        }
                        if before == .lost {
                            TextField("Wiederherstellungsschlüssel", text: $recovery, axis: .vertical)
                                .font(.mono(.subheadline))
                                .textInputAutocapitalization(.characters)
                                .autocorrectionDisabled()
                        }
                    } header: {
                        GroupHeader(title: "Gleichst du Mindpalace schon irgendwo ab?")
                    } footer: {
                        switch before {
                        case .otherDevice: GroupFooter(text: "Dann nimm nicht diesen Code. Öffne auf dem anderen Gerät „Geräte“, wähle „Gerät hinzufügen“ und scanne den Code, der dort erscheint. So bekommt dieses iPhone deine Einträge.")
                        case .lost: GroupFooter(text: "Mit dem Wiederherstellungsschlüssel holst du deine Einträge vom Gateway zurück.")
                        default: GroupFooter(text: "Mit diesem Code bekommst du einen eigenen Palace. Niemand sonst sieht deine Einträge, auch wenn andere denselben Code benutzen.")
                        }
                    }
                    .plateRow()
                }
                Section {
                    Button(action: pair) {
                        if working { WorkingDots() } else { Text("Koppeln") }
                    }
                    .disabled(working || !(joins == true || joins == false && (before == .nothing || before == .lost && !recovery.isEmpty)))
                } footer: {
                    if let problem {
                        Text(verbatim: problem).font(.ui(.footnote)).foregroundStyle(.danger)
                    } else {
                        GroupFooter(text: "Vorher legt die App eine Sicherung deiner Einträge an. Einträge beider Seiten bleiben erhalten.")
                    }
                }
                .plateRow()
            }
            .scrollContentBackground(.hidden)
            .background { Backdrop() }
            .navigationTitle("Koppeln")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Abbrechen", systemImage: "xmark", role: .cancel) { dismiss() }
                }
            }
        }
        .paper()
        .interactiveDismissDisabled(working)
        .sheet(isPresented: $scanning) {
            CodeScanner { found in
                guard store.readCode(found) != nil else { return }
                code = found
                scanning = false
            }
            .ignoresSafeArea()
        }
    }

    private func pair() {
        working = true
        problem = nil
        Task {
            do {
                let key = try await store.pair(code: code, name: name, recovery: before == .lost && store.readCode(code) == false ? recovery : nil)
                dismiss()
                done(key)
            } catch {
                problem = message(of: error)
            }
            working = false
        }
    }
}

private struct CodeHint: View {
    let isEmpty: Bool
    let joins: Bool?

    var body: some View {
        switch joins {
        case _ where isEmpty: GroupFooter(text: "Den Teamcode oder eine Einladung bekommst du von der Person, die das Gateway betreibt. Auf einem gekoppelten Gerät steht der Code unter „Gerät hinzufügen“.")
        case true?: GroupFooter(text: "Code eines gekoppelten Geräts. Du bestätigst dieses iPhone dort.")
        case false?: GroupFooter(text: "Einladung oder Teamcode des Gateways.")
        case nil: Text("Der Code ist unvollständig.").font(.ui(.footnote)).foregroundStyle(.danger)
        }
    }
}

/// The system's camera view for QR codes.
private struct CodeScanner: UIViewControllerRepresentable {
    let found: (String) -> Void

    func makeCoordinator() -> Coordinator { Coordinator(found: found) }

    func makeUIViewController(context: Context) -> DataScannerViewController {
        let scanner = DataScannerViewController(recognizedDataTypes: [.barcode(symbologies: [.qr])], isHighlightingEnabled: true)
        scanner.delegate = context.coordinator
        return scanner
    }

    func updateUIViewController(_ scanner: DataScannerViewController, context: Context) {
        try? scanner.startScanning()
    }

    static func dismantleUIViewController(_ scanner: DataScannerViewController, coordinator: Coordinator) {
        scanner.stopScanning()
    }

    final class Coordinator: NSObject, DataScannerViewControllerDelegate {
        let found: (String) -> Void

        init(found: @escaping (String) -> Void) {
            self.found = found
        }

        func dataScanner(_ scanner: DataScannerViewController, didAdd items: [RecognizedItem], allItems: [RecognizedItem]) {
            for case .barcode(let code) in items {
                if let text = code.payloadStringValue { found(text) }
            }
        }
    }
}
