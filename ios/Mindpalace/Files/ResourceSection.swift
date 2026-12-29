import QuickLook
import SwiftUI

/// Files and web addresses of an entry, with a row to add more.
struct ResourceSection: View {
    @Environment(PalaceStore.self) private var store
    let owner: Entry.ID
    let resources: [Resource]
    @State private var preview: URL?

    var body: some View {
        Section {
            ForEach(resources) { r in
                ResourceRow(resource: r, preview: $preview)
                    .swipeActions {
                        Button("Entfernen", systemImage: "trash", role: .destructive) { store.removeResource(r.id, of: owner) }
                    }
            }
            AttachMenu { store.addFiles($0, to: owner) } label: {
                HStack(spacing: 12) {
                    Image(systemName: "paperclip").foregroundStyle(.inkFaint).frame(width: 21)
                    Text("Datei hinzufügen").foregroundStyle(.inkMuted)
                    Spacer()
                }
                .contentShape(.rect)
            }
            .quickLookPreview($preview)
        } header: {
            GroupHeader(title: "Dateien und Links", count: resources.isEmpty ? nil : resources.count)
        }
        .plateRow()
    }
}

private struct ResourceRow: View {
    @Environment(PalaceStore.self) private var store
    let resource: Resource
    @Binding var preview: URL?
    @State private var opening = false
    @State private var local: URL?

    var body: some View {
        if let url = resource.url {
            Link(destination: url) {
                HStack(spacing: 12) {
                    Image(systemName: "globe").foregroundStyle(.inkMuted).frame(width: 40, height: 40)
                    Text(verbatim: resource.name).lineLimit(2)
                }
            }
        } else if let size = resource.size {
            Button(action: open) {
                HStack(spacing: 12) {
                    FileThumb(name: resource.name, url: local)
                    VStack(alignment: .leading, spacing: 3) {
                        Text(verbatim: resource.name).lineLimit(2)
                        HStack(spacing: 6) {
                            Text(size, format: .byteCount(style: .memory, spellsOutZero: false)).font(.mono(.caption))
                            if !resource.isHere { Text("Wird beim Öffnen geladen") }
                        }
                        .font(.ui(.caption))
                        .foregroundStyle(.inkMuted)
                    }
                    Spacer(minLength: 0)
                    if opening { WorkingDots() }
                }
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .disabled(opening)
            .task(id: resource.isHere) {
                // only for the small picture, and only when it costs no download
                if resource.isHere && FileKind.isImage(resource.name) { local = await store.openFile(resource.id) }
            }
        } else {
            VStack(alignment: .leading, spacing: 3) {
                Label { Text(verbatim: resource.name) } icon: { Image(systemName: "doc").foregroundStyle(.inkMuted) }
                Text("Liegt nur auf „\(resource.device ?? String(localized: "einem anderen Gerät"))“")
                    .font(.ui(.footnote))
                    .foregroundStyle(.inkMuted)
            }
        }
    }

    private func open() {
        opening = true
        Task {
            if let url = await store.openFile(resource.id) { preview = url }
            opening = false
        }
    }
}
