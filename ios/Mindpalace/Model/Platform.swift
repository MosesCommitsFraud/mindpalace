import Foundation
import FoundationModels
import PalaceCore
import Security
import UserNotifications

/// Keys stay on this iPhone: they are not part of backups and do not move to a new one.
nonisolated final class Keychain: Secrets {
    private func query(_ name: String) -> [CFString: Any] {
        [kSecClass: kSecClassGenericPassword, kSecAttrService: Bundle.main.bundleIdentifier ?? "mindpalace", kSecAttrAccount: name]
    }

    func read(name: String) -> Data? {
        var q = query(name)
        q[kSecReturnData] = true
        var found: CFTypeRef?
        return SecItemCopyMatching(q as CFDictionary, &found) == errSecSuccess ? found as? Data : nil
    }

    func write(name: String, value: Data?) -> Bool {
        let gone = SecItemDelete(query(name) as CFDictionary)
        guard let value else { return gone == errSecSuccess || gone == errSecItemNotFound }
        var q = query(name)
        q[kSecValueData] = value
        // readable in the background, for the sync after the first unlock
        q[kSecAttrAccessible] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        return SecItemAdd(q as CFDictionary, nil) == errSecSuccess
    }
}

/// Apple's model on the iPhone. It is made to follow the JSON schema the core asks for.
nonisolated final class AppleModel: OnDeviceModel {
    func unavailable() -> String? {
        switch SystemLanguageModel.default.availability {
        case .available: nil
        case .unavailable(.deviceNotEligible): String(localized: "Dieses iPhone unterstützt Apple Intelligence nicht.")
        case .unavailable(.appleIntelligenceNotEnabled): String(localized: "Apple Intelligence ist in den iPhone-Einstellungen ausgeschaltet.")
        case .unavailable(.modelNotReady): String(localized: "Das Modell wird noch geladen. Versuch es später noch einmal.")
        case .unavailable: String(localized: "Das Modell ist gerade nicht verfügbar.")
        }
    }

    /// The same question gets the same answer. Xcode 27 has renamed the parameter.
    private static var options: GenerationOptions {
        #if compiler(>=6.4)
        GenerationOptions(samplingMode: .greedy)
        #else
        GenerationOptions(sampling: .greedy)
        #endif
    }

    func ask(prompt: String, schema: String) async throws -> String {
        do {
            let json = try JSONSerialization.jsonObject(with: Data(schema.utf8)) as? [String: Any] ?? [:]
            let root = try GenerationSchema(root: Self.schema(json, name: "Answer"), dependencies: [])
            let answer = try await LanguageModelSession().respond(to: prompt, schema: root, options: Self.options)
            return answer.content.jsonString
        } catch let error as LanguageModelSession.GenerationError {
            let text = switch error {
            case .exceededContextWindowSize: String(localized: "Das ist zu viel Text für das Modell auf dem iPhone.")
            case .guardrailViolation, .refusal: String(localized: "Das Modell auf dem iPhone möchte diesen Text nicht bearbeiten.")
            case .unsupportedLanguageOrLocale: String(localized: "Das Modell auf dem iPhone kann diese Sprache nicht.")
            default: error.localizedDescription
            }
            throw PalaceError.Message(text: text)
        } catch {
            throw PalaceError.Message(text: error.localizedDescription)
        }
    }

    /// The part of JSON Schema the core uses: objects, arrays, strings, enums and booleans.
    private static func schema(_ s: [String: Any], name: String) -> DynamicGenerationSchema {
        switch s["type"] as? String {
        case "object":
            let fields = s["properties"] as? [String: [String: Any]] ?? [:]
            // "required" also carries the order the prompts rely on
            let order = s["required"] as? [String] ?? []
            let names = order.filter { fields[$0] != nil } + fields.keys.filter { !order.contains($0) }.sorted()
            return DynamicGenerationSchema(name: name, properties: names.map { key in
                .init(name: key, schema: schema(fields[key] ?? [:], name: name + key.capitalized), isOptional: !order.contains(key))
            })
        case "array":
            return DynamicGenerationSchema(arrayOf: schema(s["items"] as? [String: Any] ?? [:], name: name + "Item"))
        case "boolean":
            return DynamicGenerationSchema(type: Bool.self)
        case "integer":
            return DynamicGenerationSchema(type: Int.self)
        case "number":
            return DynamicGenerationSchema(type: Double.self)
        default:
            if let choices = s["enum"] as? [String] { return DynamicGenerationSchema(name: name, anyOf: choices) }
            return DynamicGenerationSchema(type: String.self)
        }
    }
}

/// Keeps the iPhone's own list of notifications in step with the core's reminders.
final class Reminders: NSObject {
    var open: ((Entry.ID) -> Void)?
    private var planned: [ReminderView] = []
    private var task: Task<Void, Never>?

    override init() {
        super.init()
        UNUserNotificationCenter.current().delegate = self
    }

    /// Asks for permission the first time there is something to remind of.
    func update(_ core: Palace) {
        guard task == nil else { return }
        task = Task {
            try? await Task.sleep(for: .seconds(1))
            task = nil
            let next = core.reminders()
            guard next != planned else { return }
            let center = UNUserNotificationCenter.current()
            if !next.isEmpty {
                guard (try? await center.requestAuthorization(options: [.alert, .sound])) == true else { return }
            }
            planned = next
            center.removeAllPendingNotificationRequests()
            for r in next {
                let content = UNMutableNotificationContent()
                content.title = r.title
                content.body = r.body
                content.sound = .default
                content.userInfo = ["entry": r.entry]
                let at = Calendar.current.dateComponents([.year, .month, .day, .hour, .minute], from: Date(ms: r.at))
                let trigger = UNCalendarNotificationTrigger(dateMatching: at, repeats: false)
                try? await center.add(UNNotificationRequest(identifier: "\(r.entry) \(r.at)", content: content, trigger: trigger))
            }
        }
    }
}

extension Reminders: UNUserNotificationCenterDelegate {
    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter, willPresent notification: UNNotification) async -> UNNotificationPresentationOptions {
        [.banner, .sound, .list]
    }

    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse) async {
        guard let id = response.notification.request.content.userInfo["entry"] as? String else { return }
        await MainActor.run { open?(id) }
    }
}
