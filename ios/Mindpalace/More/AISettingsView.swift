import SwiftUI

struct AISettingsView: View {
    @Environment(PalaceStore.self) private var store
    @State private var choice = AIRoute.off
    /// What the user still has to agree to.
    @State private var asking: Request?

    struct Request {
        let settings: AISettings
        let key: String?
        let recipient: String
    }

    var body: some View {
        let appleProblem = store.appleProblem
        List {
            Section {
                AIOption(title: "Aus", text: "Du sortierst und formulierst selbst.", selected: choice == .off) { use(.off) }
                AIOption(title: "Apple-Modell", text: appleProblem.map { "\($0)" } ?? "Läuft auf dem iPhone, nichts verlässt das Gerät. Schafft nur kurze Texte.", selected: choice == .apple) { use(.apple) }
                    .disabled(appleProblem != nil && choice != .apple)
                AIOption(title: "Eigener Server", text: "Jeder Server mit OpenAI-kompatibler Schnittstelle, den das iPhone direkt erreicht.", selected: choice == .server) { choice = .server }
                if store.sync.isPaired {
                    AIOption(title: "Über das Gateway", text: "Die KI deines Gateways, auch von unterwegs.", selected: choice == .gateway) { use(.gateway) }
                }
            } footer: {
                GroupFooter(text: "Die KI formuliert Notizen aus und beantwortet Fragen. Alles andere geht immer auch ohne.")
            }
            if choice == .server {
                ServerSection(current: store.ai) { asked($0, key: $1, recipient: $0.name.isEmpty ? $0.address : $0.name) }
            }
            if choice == .gateway && store.ai.route == .gateway {
                GatewaySection(model: store.ai.gatewayModel) { model in
                    var s = store.ai
                    s.gatewayModel = model
                    store.setAI(s)
                }
            }
        }
        .palaceList()
        .navigationTitle("KI")
        .navigationBarTitleDisplayMode(.inline)
        .onAppear { choice = store.ai.route }
        .alert("Notizen an „\(asking?.recipient ?? "")“ senden?", isPresented: Binding { asking != nil } set: { if !$0 { asking = nil } }, presenting: asking) { request in
            Button("Erlauben") { store.setAI(request.settings, key: request.key, agreed: true) }
            Button("Abbrechen", role: .cancel) { choice = store.ai.route }
        } message: { _ in
            Text("Zum Ausformulieren und Fragen schickt Mindpalace die Notiz, deine Themen, Personen und passende Einträge dorthin, für die KI lesbar. Du kannst das jederzeit wieder ausschalten.")
        }
    }

    private func use(_ route: AIRoute) {
        choice = route
        var s = store.ai
        s.route = route
        asked(s, key: nil, recipient: String(localized: "Gateway"))
    }

    private func asked(_ s: AISettings, key: String?, recipient: String) {
        if store.needsConsent(s) {
            asking = Request(settings: s, key: key, recipient: recipient)
        } else {
            store.setAI(s, key: key)
        }
    }
}

private struct AIOption: View {
    @Environment(\.isEnabled) private var isEnabled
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
                        .foregroundStyle(isEnabled ? .ink : .inkFaint)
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

/// The address is tried before it is used; the test sends no notes.
private struct ServerSection: View {
    private enum Check { case none, running, failed(String), worked(models: [String], structured: Bool) }

    @Environment(PalaceStore.self) private var store
    @State private var server: AISettings
    @State private var key = ""
    @State private var check = Check.none
    let use: (AISettings, _ key: String?) -> Void

    init(current: AISettings, use: @escaping (AISettings, String?) -> Void) {
        var s = current
        s.route = .server
        _server = State(initialValue: s)
        self.use = use
    }

    var body: some View {
        Section {
            TextField("Adresse", text: $server.address, prompt: Text(verbatim: "https://ki.example.org/v1"))
                .textContentType(.URL)
                .keyboardType(.URL)
            TextField("Modell (leer: das erste)", text: $server.model)
            SecureField(store.hasAIKey ? "API-Schlüssel (gespeichert)" : "API-Schlüssel (optional)", text: $key)
            TextField("Anzeigename (optional)", text: $server.name)
            Button("Testen und verwenden", action: test)
                .disabled(server.address.isEmpty || running)
        } header: {
            GroupHeader(title: "Server")
        } footer: {
            switch check {
            case .none: GroupFooter(text: "Der Test schickt nur einen Beispielsatz, keine Notizen. Öffentliche Adressen brauchen https://.")
            case .running: HStack { WorkingDots(); GroupFooter(text: "Verbindung wird getestet") }
            case .failed(let text): Text(verbatim: text).font(.ui(.footnote)).foregroundStyle(.danger)
            case .worked(_, true): GroupFooter(text: "Funktioniert.")
            case .worked(_, false): GroupFooter(text: "Funktioniert. Der Server kennt keine festen Antwortformate, Mindpalace beschreibt sie ihm stattdessen im Text.")
            }
        }
        .textInputAutocapitalization(.never)
        .autocorrectionDisabled()
        .plateRow()
        if case .worked(let models, _) = check, models.count > 1 {
            Section {
                ForEach(models, id: \.self) { model in
                    AIOption(title: "\(model)", text: "", selected: model == server.model) {
                        server.model = model
                        use(server, nil)
                    }
                }
            } header: {
                GroupHeader(title: "Modelle", count: models.count)
            }
        }
    }

    private var running: Bool { if case .running = check { true } else { false } }

    private func test() {
        check = .running
        let newKey = key.isEmpty ? nil : key
        Task {
            do {
                let (worked, models) = try await store.check(server, key: newKey)
                server = worked
                check = .worked(models: models, structured: !worked.schemaInPrompt)
                use(worked, newKey)
                key = ""
            } catch {
                check = .failed(message(of: error))
            }
        }
    }
}

private struct GatewaySection: View {
    @Environment(PalaceStore.self) private var store
    let model: String
    let choose: (String) -> Void
    @State private var models: [String] = []
    @State private var problem: String?

    var body: some View {
        Section {
            if let problem {
                Text(verbatim: problem).font(.ui(.footnote)).foregroundStyle(.danger)
            } else if models.isEmpty {
                WorkingDots()
            }
            ForEach(models, id: \.self) { name in
                AIOption(title: "\(name)", text: name == models.first ? "Vorgabe des Gateways" : "", selected: name == model || (model.isEmpty && name == models.first)) {
                    choose(name == models.first ? "" : name)
                }
            }
        } header: {
            // on the section itself every row would ask again
            GroupHeader(title: "Modell")
                .task {
                    do { models = try await store.gatewayModels() } catch { problem = message(of: error) }
                }
        }
        .plateRow()
    }
}
