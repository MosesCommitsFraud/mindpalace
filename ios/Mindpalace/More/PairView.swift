import SwiftUI
import VisionKit

/// Takes the code of the gateway or of another device: scanned, pasted or typed.
struct PairView: View {
    @Environment(PalaceStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @State private var code = ""
    @State private var name = UIDevice.current.name
    @State private var recovery = ""
    @State private var recovers = false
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
                        Toggle("Vorhandenen Palace zurückholen", isOn: $recovers)
                        if recovers {
                            TextField("Wiederherstellungsschlüssel", text: $recovery, axis: .vertical)
                                .font(.mono(.subheadline))
                                .textInputAutocapitalization(.characters)
                                .autocorrectionDisabled()
                        }
                    } footer: {
                        GroupFooter(text: "Nur nötig, wenn du alle bisherigen Geräte verloren hast.")
                    }
                    .plateRow()
                }
                Section {
                    Button(action: pair) {
                        if working { WorkingDots() } else { Text("Koppeln") }
                    }
                    .disabled(joins == nil || working || (recovers && recovery.isEmpty))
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
            .background(Color.canvas)
            .navigationTitle("Koppeln")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Abbrechen", systemImage: "xmark", role: .cancel) { dismiss() }
                }
            }
        }
        .font(.ui(.body))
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
                let key = try await store.pair(code: code, name: name, recovery: recovers ? recovery : nil)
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
        case _ where isEmpty: GroupFooter(text: "Am Gateway erzeugt „mindpalace-gateway invite“ eine Einladung. Auf einem gekoppelten Gerät steht der Code unter „Gerät hinzufügen“.")
        case true?: GroupFooter(text: "Code eines gekoppelten Geräts. Du bestätigst dieses iPhone dort.")
        case false?: GroupFooter(text: "Einladung des Gateways.")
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
