import CoreTransferable
import PhotosUI
import SwiftUI
import UniformTypeIdentifiers

/// The ways to a file: camera, photos and the Files app. What is chosen is copied and handed over.
struct AttachMenu<More: View, MenuLabel: View>: View {
    @Environment(PalaceStore.self) private var store
    let add: ([PickedFile]) -> Void
    /// What else can be added here, above the files.
    @ViewBuilder let more: More
    @ViewBuilder let label: MenuLabel
    @State private var shooting = false
    @State private var choosingPhotos = false
    @State private var choosingFiles = false
    @State private var photos: [PhotosPickerItem] = []
    @State private var loading = false

    var body: some View {
        Menu {
            more
            Button("Dateien", systemImage: "folder") { choosingFiles = true }
            Button("Fotos und Videos", systemImage: "photo.on.rectangle") { choosingPhotos = true }
            if UIImagePickerController.isSourceTypeAvailable(.camera) {
                Button("Foto aufnehmen", systemImage: "camera") { shooting = true }
            }
        } label: {
            if loading { WorkingDots() } else { label }
        }
        .disabled(loading)
        // "compatible": a PC cannot show Apple's own photo format
        .photosPicker(isPresented: $choosingPhotos, selection: $photos, maxSelectionCount: 10, preferredItemEncoding: .compatible)
        .onChange(of: photos) { _, chosen in
            guard !chosen.isEmpty else { return }
            photos = []
            loading = true
            Task {
                await load(chosen)
                loading = false
            }
        }
        .fileImporter(isPresented: $choosingFiles, allowedContentTypes: [.item], allowsMultipleSelection: true) { result in
            do {
                add(try result.get().map(PickedFile.copy))
            } catch {
                store.failure = error.localizedDescription
            }
        }
        .fullScreenCover(isPresented: $shooting) {
            CameraView { image in
                shooting = false
                guard let data = image?.jpegData(compressionQuality: 0.85) else { return }
                do { add([try PickedFile.write(data, name: "\(PickedFile.stamp()).jpg")]) } catch { store.failure = error.localizedDescription }
            }
            .ignoresSafeArea()
        }
    }

    private func load(_ items: [PhotosPickerItem]) async {
        var files: [PickedFile] = []
        for (i, item) in items.enumerated() {
            do {
                guard let copy = try await item.loadTransferable(type: CopiedMedia.self) else { continue }
                // the names photos have ("IMG_4711") say less than the time
                let name = PickedFile.stamp() + (items.count > 1 ? " (\(i + 1))" : "")
                files.append(PickedFile(name: "\(name).\(copy.url.pathExtension.lowercased())", url: copy.url))
            } catch {
                store.failure = error.localizedDescription
            }
        }
        if !files.isEmpty { add(files) }
    }
}

extension AttachMenu where More == EmptyView {
    init(add: @escaping ([PickedFile]) -> Void, @ViewBuilder label: () -> MenuLabel) {
        self.init(add: add, more: { EmptyView() }, label: label)
    }
}

extension PickedFile {
    nonisolated static func place(_ name: String) throws -> URL {
        let folder = URL.temporaryDirectory.appending(path: "Picked/\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        return folder.appending(path: name)
    }

    static func copy(_ url: URL) throws -> PickedFile {
        let open = url.startAccessingSecurityScopedResource()
        defer { if open { url.stopAccessingSecurityScopedResource() } }
        let to = try place(url.lastPathComponent)
        try FileManager.default.copyItem(at: url, to: to)
        return PickedFile(name: url.lastPathComponent, url: to)
    }

    static func write(_ data: Data, name: String) throws -> PickedFile {
        let to = try place(name)
        try data.write(to: to)
        return PickedFile(name: name, url: to)
    }

    static func stamp() -> String {
        String(localized: "Aufnahme \(Date.now.formatted(.verbatim("\(year: .defaultDigits)-\(month: .twoDigits)-\(day: .twoDigits) \(hour: .twoDigits(clock: .twentyFourHour, hourCycle: .zeroBased)).\(minute: .twoDigits)", timeZone: .current, calendar: .current)))")
    }

    /// The copies are only needed until the palace has taken them over.
    static func tidy() {
        try? FileManager.default.removeItem(at: URL.temporaryDirectory.appending(path: "Picked"))
    }
}

/// A photo or video as a file, never as a whole in memory.
private nonisolated struct CopiedMedia: Transferable {
    let url: URL

    static var transferRepresentation: some TransferRepresentation {
        FileRepresentation(importedContentType: .image) { try copy($0) }
        FileRepresentation(importedContentType: .movie) { try copy($0) }
    }

    private static func copy(_ received: ReceivedTransferredFile) throws -> CopiedMedia {
        let to = try PickedFile.place(received.file.lastPathComponent)
        try FileManager.default.copyItem(at: received.file, to: to)
        return CopiedMedia(url: to)
    }
}

/// The system's camera.
private struct CameraView: UIViewControllerRepresentable {
    let done: (UIImage?) -> Void

    func makeCoordinator() -> Coordinator { Coordinator(done: done) }

    func makeUIViewController(context: Context) -> UIImagePickerController {
        let camera = UIImagePickerController()
        camera.sourceType = .camera
        camera.delegate = context.coordinator
        return camera
    }

    func updateUIViewController(_ camera: UIImagePickerController, context: Context) {}

    final class Coordinator: NSObject, UIImagePickerControllerDelegate, UINavigationControllerDelegate {
        let done: (UIImage?) -> Void

        init(done: @escaping (UIImage?) -> Void) {
            self.done = done
        }

        func imagePickerController(_ picker: UIImagePickerController, didFinishPickingMediaWithInfo info: [UIImagePickerController.InfoKey: Any]) {
            done(info[.originalImage] as? UIImage)
        }

        func imagePickerControllerDidCancel(_ picker: UIImagePickerController) {
            done(nil)
        }
    }
}

enum FileKind {
    static func icon(_ name: String) -> String {
        guard let type = UTType(filenameExtension: URL(filePath: name).pathExtension) else { return "doc" }
        return switch true {
        case type.conforms(to: .image): "photo"
        case type.conforms(to: .audiovisualContent): "film"
        case type.conforms(to: .pdf): "doc.richtext"
        case type.conforms(to: .spreadsheet): "tablecells"
        case type.conforms(to: .archive): "doc.zipper"
        case type.conforms(to: .text): "doc.text"
        default: "doc"
        }
    }

    static func isImage(_ name: String) -> Bool {
        UTType(filenameExtension: URL(filePath: name).pathExtension)?.conforms(to: .image) == true
    }
}

/// A small picture of a file, or the icon of its kind.
struct FileThumb: View {
    let name: String
    /// Where the picture is read from; nil shows the icon.
    let url: URL?
    var size: CGFloat = 40
    @State private var image: CGImage?

    var body: some View {
        ZStack {
            if let image {
                Image(decorative: image, scale: 1).resizable().scaledToFill()
            } else {
                Image(systemName: FileKind.icon(name)).foregroundStyle(.inkMuted)
            }
        }
        .frame(width: size, height: size)
        .background(Color.fill)
        .clipShape(.rect(cornerRadius: size * 0.24))
        .accessibilityHidden(true)
        .task(id: url) {
            guard let url, FileKind.isImage(name) else { return }
            image = await Self.load(url, pixels: size * 3)
        }
    }

    /// Reads only as much of the picture as is shown.
    @concurrent private nonisolated static func load(_ url: URL, pixels: CGFloat) async -> CGImage? {
        guard let source = CGImageSourceCreateWithURL(url as CFURL, nil) else { return nil }
        return CGImageSourceCreateThumbnailAtIndex(source, 0, [
            kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: pixels,
        ] as CFDictionary)
    }
}
