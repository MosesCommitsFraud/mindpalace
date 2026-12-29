import SwiftUI
import UniformTypeIdentifiers

/// The same ZIP the PC app writes and reads.
struct PalaceArchive: FileDocument {
    static let readableContentTypes = [UTType.zip]
    let name: String
    let data: Data

    init(name: String, data: Data) {
        (self.name, self.data) = (name, data)
    }

    init(configuration: ReadConfiguration) throws {
        self.init(name: "", data: configuration.file.regularFileContents ?? Data())
    }

    func fileWrapper(configuration: WriteConfiguration) throws -> FileWrapper {
        FileWrapper(regularFileWithContents: data)
    }
}

struct DataView: View {
    @Environment(PalaceStore.self) private var store
    @State private var archive: PalaceArchive?
    @State private var importing = false

    var body: some View {
        List {
            Section {
                Button("Alles exportieren", systemImage: "square.and.arrow.up") { archive = store.export() }
                Button("Aus Datei importieren", systemImage: "square.and.arrow.down") { importing = true }
            } footer: {
                GroupFooter(text: "Eine ZIP-Datei im selben Format wie am PC, mit lesbaren Markdown-Dateien. Sie ist nicht verschlüsselt. Beim Import bleiben deine Einträge erhalten, nur gleiche werden ersetzt.")
            }
            .plateRow()
        }
        .palaceList()
        .navigationTitle("Export und Import")
        .navigationBarTitleDisplayMode(.inline)
        .fileExporter(isPresented: Binding { archive != nil } set: { if !$0 { archive = nil } }, document: archive, contentType: .zip, defaultFilename: archive?.name) { result in
            if case .failure(let error) = result { store.failure = error.localizedDescription }
        }
        .fileImporter(isPresented: $importing, allowedContentTypes: [.zip, .json]) { result in
            switch result {
            case .success(let url): store.importFile(url)
            case .failure(let error): store.failure = error.localizedDescription
            }
        }
    }
}
