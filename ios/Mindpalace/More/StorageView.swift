import SwiftUI

/// How much the palace takes, at the gateway and on this iPhone.
struct StorageView: View {
    @Environment(PalaceStore.self) private var store
    @State private var problem: String?
    @State private var asking = false
    @State private var freeing = false

    var body: some View {
        let info = store.storage
        let removable = info.list.filter { $0.isHere && $0.isOnServer }.reduce(0) { $0 + $1.size }
        List {
            if store.sync.isPaired {
                Section {
                    if let server = info.server {
                        ServerMeter(server: server)
                    } else if asking {
                        WorkingDots()
                    }
                    if let text = info.problem ?? problem {
                        Text(verbatim: text).font(.ui(.footnote)).foregroundStyle(.danger)
                    }
                } header: {
                    GroupHeader(title: "Auf dem Server")
                } footer: {
                    if info.server != nil { GroupFooter(text: "Einträge, Dateien und ihre Namen liegen dort verschlüsselt. Wer das Gateway betreibt, legt die Grenze fest und kann Dateien löschen. Sichtbar sind dort Größe und Art der Dateien, die Namen deiner Geräte und dein Name aus „Das bin ich“.") }
                }
                .plateRow()
            }
            Section {
                AmountRow(title: "Einträge, Themen und Chats", bytes: info.entries, color: .ink)
                AmountRow(title: "Dateien", bytes: info.files, color: .inkFaint)
                if removable > 0 {
                    Button {
                        freeing = true
                        Task {
                            await store.freeSpace()
                            freeing = false
                        }
                    } label: {
                        if freeing { WorkingDots() } else { Text("\(removable.formatted(.byteCount(style: .memory, spellsOutZero: false))) freigeben") }
                    }
                    .disabled(freeing)
                }
            } header: {
                GroupHeader(title: "Auf diesem iPhone")
            } footer: {
                if removable > 0 { GroupFooter(text: "Entfernt Dateien von diesem iPhone, die auch auf dem Server liegen. Beim Öffnen werden sie wieder geladen.") }
            }
            .plateRow()
            if !info.list.isEmpty {
                Section {
                    ForEach(info.list) { FileRow(file: $0, paired: store.sync.isPaired) }
                } header: {
                    GroupHeader(title: "Dateien nach Größe", count: info.list.count)
                } footer: {
                    if info.list.contains(where: \.isDeletedOnServer) {
                        GroupFooter(text: "Auf dem Server löscht Dateien, wer das Gateway betreibt. Danach gibt es sie nur noch auf Geräten, die sie schon haben. Sie werden nicht wieder hochgeladen.")
                    }
                }
                .plateRow()
            }
        }
        .palaceList()
        .navigationTitle("Speicher")
        .navigationBarTitleDisplayMode(.inline)
        .refreshable { await ask() }
        .task { await ask() }
    }

    private func ask() async {
        guard store.sync.isPaired else { return }
        asking = true
        problem = await store.refreshStorage()
        asking = false
    }
}

private struct ServerMeter: View {
    let server: StorageInfo.Server

    var body: some View {
        let share = server.limit > 0 ? min(1, Double(server.used) / Double(server.limit)) : 0
        VStack(alignment: .leading, spacing: 14) {
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Text(server.used, format: .byteCount(style: .memory, spellsOutZero: false))
                    .font(.ui(.title, weight: .semibold))
                    .monospacedDigit()
                Text("von \(server.limit.formatted(.byteCount(style: .memory, spellsOutZero: false)))")
                    .foregroundStyle(.inkMuted)
            }
            GeometryReader { space in
                // even a little is visible
                let width = { (part: Int64) in part == 0 || server.limit == 0 ? 0 : max(4, space.size.width * Double(part) / Double(server.limit)) }
                HStack(spacing: 2) {
                    Rectangle().fill(share > 0.9 ? .danger : .ink).frame(width: width(server.entries))
                    Rectangle().fill(.inkFaint).frame(width: width(server.files))
                    Spacer(minLength: 0)
                }
            }
            .frame(height: 12)
            .background(Color.fill)
            .clipShape(.rect(cornerRadius: 4))
            .accessibilityHidden(true)
            VStack(spacing: 8) {
                AmountRow(title: "Einträge, Themen und Chats", bytes: server.entries, color: .ink)
                AmountRow(title: "Dateien", bytes: server.files, color: .inkFaint)
            }
        }
        .padding(.vertical, 6)
    }
}

private struct AmountRow: View {
    let title: LocalizedStringResource
    let bytes: Int64
    let color: Color

    var body: some View {
        HStack(spacing: 10) {
            Circle().fill(color).frame(width: 8, height: 8).accessibilityHidden(true)
            Text(title)
            Spacer()
            Text(bytes, format: .byteCount(style: .memory, spellsOutZero: false))
                .monospacedDigit()
                .foregroundStyle(.inkMuted)
        }
        .font(.ui(.subheadline))
    }
}

private struct FileRow: View {
    @Environment(PalaceStore.self) private var store
    let file: StorageInfo.File
    let paired: Bool

    private var place: LocalizedStringResource? {
        if file.isDeletedOnServer {
            return file.isHere ? "Auf dem Server gelöscht, noch hier" : "Auf dem Server gelöscht, nicht hier"
        }
        return switch (file.isHere, file.isOnServer) {
        case (true, true): "Hier und auf dem Server"
        case (false, true): "Nur auf dem Server"
        case (true, false): paired ? "Noch nicht auf dem Server" : nil
        case (false, false): "Noch nicht angekommen"
        }
    }

    var body: some View {
        if let entry = store.entry(file.owner) {
            NavigationLink(value: Route.entry(entry.id)) { row(entry.title) }
        } else {
            row(store.topic(file.owner)?.path ?? "")
        }
    }

    private func row(_ owner: String) -> some View {
        HStack(spacing: 12) {
            Image(systemName: FileKind.icon(file.name)).foregroundStyle(.inkMuted).frame(width: 22)
            VStack(alignment: .leading, spacing: 3) {
                Text(verbatim: file.name).lineLimit(1)
                Text(verbatim: owner).lineLimit(1).font(.ui(.footnote)).foregroundStyle(.inkMuted)
                if let place { Text(place).font(.ui(.caption)).foregroundStyle(.inkFaint) }
            }
            Spacer(minLength: 0)
            Text(file.size, format: .byteCount(style: .memory, spellsOutZero: false))
                .font(.ui(.footnote))
                .monospacedDigit()
                .foregroundStyle(.inkMuted)
        }
    }
}
