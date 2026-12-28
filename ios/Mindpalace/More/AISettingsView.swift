import SwiftUI

struct AISettingsView: View {
    @Environment(PalaceStore.self) private var store
    @State private var asking = false

    var body: some View {
        @Bindable var store = store
        List {
            Section {
                AIOption(title: "Aus", text: "Du sortierst und formulierst selbst.", selected: store.ai == .off) { store.ai = .off }
                AIOption(title: "Apple-Modell", text: "Läuft auf dem iPhone. Braucht Apple Intelligence.", selected: store.ai == .apple) { store.ai = .apple }
                AIOption(title: "Eigener Server", text: "Jeder Server mit OpenAI-kompatibler Schnittstelle.", selected: store.ai == .server) { asking = true }
            } footer: {
                GroupFooter(text: "Die KI formuliert Notizen aus und beantwortet Fragen. Alles andere geht immer auch ohne.")
            }
            if store.ai == .server {
                ServerSection(server: $store.server)
            }
        }
        .palaceList()
        .navigationTitle("KI")
        .navigationBarTitleDisplayMode(.inline)
        .alert("Notizen an deinen Server senden?", isPresented: $asking) {
            Button("Erlauben") { store.ai = .server }
            Button("Abbrechen", role: .cancel) {}
        } message: {
            Text("Zum Ausformulieren und Fragen schickt Mindpalace die Notiz, deine Themen, Personen und passende Einträge an die Adresse, die du einträgst. Du kannst das jederzeit wieder ausschalten.")
        }
    }
}

private struct AIOption: View {
    let title: LocalizedStringResource
    let text: LocalizedStringResource
    let selected: Bool
    let select: () -> Void

    var body: some View {
        Button(action: select) {
            HStack {
                VStack(alignment: .leading, spacing: 3) {
                    Text(title)
                        .font(.ui(.body, weight: .medium))
                    Text(text)
                        .font(.ui(.footnote))
                        .foregroundStyle(.inkMuted)
                }
                Spacer()
                Image(systemName: "checkmark")
                    .fontWeight(.semibold)
                    .opacity(selected ? 1 : 0)
                    .accessibilityHidden(true)
            }
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(selected ? .isSelected : [])
        .plateRow()
    }
}

private struct ServerSection: View {
    @Binding var server: AIServer

    var body: some View {
        Section {
            TextField("Adresse", text: $server.address, prompt: Text(verbatim: "http://ki-server.example:8000/v1"))
                .textContentType(.URL)
                .keyboardType(.URL)
            TextField("Modell", text: $server.model)
            SecureField("API-Schlüssel (optional)", text: $server.key)
            TextField("Anzeigename (optional)", text: $server.name)
            Button("Verbindung testen") {}
                .disabled(true)
        } header: {
            GroupHeader(title: "Server")
        } footer: {
            GroupFooter(text: "In dieser Klick-Version wird nichts gesendet. Der Test folgt mit der echten Anbindung.")
        }
        .textInputAutocapitalization(.never)
        .autocorrectionDisabled()
        .plateRow()
    }
}
