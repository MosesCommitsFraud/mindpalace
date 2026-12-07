// Settings › Benachrichtigungen (DevBench NotificationSettings / snooze options look).
import { useState } from "react";
import { formatReminder, NOTIFICATION_SNOOZE, scheduledEntries, snoozeOptions } from "../../shared/reminders";
import { showToast, updateSettings, useStore } from "../lib/store";
import { Button } from "./db/button";
import { SettingsPageContainer, SettingsRow, SettingsSection } from "./db/settings/settingsLayout";
import { Switch } from "./db/switch";
import { SimpleSelect } from "./SimpleSelect";

const TIMES = ["07:00", "08:00", "09:00", "10:00", "12:00", "14:00", "17:00"];

export function NotificationSettingsPage() {
  const s = useStore((st) => st.settings)!;
  const entries = useStore((st) => st.data.entries);
  const n = s.notifications;
  const [testing, setTesting] = useState(false);
  const now = Date.now();
  const upcoming = scheduledEntries(entries)
    .filter((e) => e.remindAt! > now)
    .sort((a, b) => a.remindAt! - b.remindAt!);
  const timeOptions = [{ value: "", label: "Aus" }, ...[...new Set([...TIMES, ...(n.defaultReminderTime ? [n.defaultReminderTime] : [])])].sort().map((t) => ({ value: t, label: `${t.replace(/^0/, "")} Uhr am Fälligkeitstag` }))];
  const set = (patch: Partial<typeof n>) => void updateSettings({ notifications: { ...n, ...patch } });

  return (
    <SettingsPageContainer>
      <SettingsSection title="Erinnerungen">
        <SettingsRow
          title="Benachrichtigungen"
          description="Windows-Benachrichtigung zur Erinnerungszeit, mit „Erledigt“ und „Später“. Funktioniert, solange Mindpalace läuft – verpasste Erinnerungen kommen beim nächsten Start oder nach dem Aufwachen."
          control={<Switch checked={n.enabled} onCheckedChange={(v) => set({ enabled: !!v })} aria-label="Benachrichtigungen" />}
        />
        <SettingsRow
          title="Standard-Erinnerung"
          description="Neue Aufgaben mit Fälligkeitsdatum bekommen automatisch eine Erinnerung. Pro Eintrag änderbar."
          control={<SimpleSelect className="w-full sm:w-56" ariaLabel="Standard-Erinnerung" value={n.defaultReminderTime} onChange={(v) => set({ defaultReminderTime: v })} options={timeOptions} />}
          disabledReason={n.enabled ? undefined : "Benachrichtigungen sind aus."}
        />
        <SettingsRow
          title="Test-Benachrichtigung"
          description="Zeigt eine Beispiel-Benachrichtigung. Erscheint nichts, prüfe „Benachrichtigungen“ und „Nicht stören“ in den Windows-Einstellungen."
          control={
            <Button
              size="sm"
              variant="outline"
              disabled={testing}
              onClick={async () => {
                setTesting(true);
                const ok = await window.mindpalace.reminders.test();
                setTesting(false);
                if (!ok) showToast("Dieses System unterstützt keine Benachrichtigungen.");
              }}
            >
              Testen
            </Button>
          }
        />
      </SettingsSection>
      <SettingsSection title="Später-Optionen">
        <SettingsRow
          title="Im Erinnerungsmenü"
          description="Auswahl im Menü „Erinnerung …“ eines Eintrags, die früheste zuerst. Bereits vergangene Zeiten (z. B. „Heute 18:00“ am Abend) werden ausgeblendet."
          status={`Menü jetzt: ${snoozeOptions(now).map((o) => o.label).join(", ")}, Benutzerdefiniert …`}
        />
        <SettingsRow title="In der Benachrichtigung" description="„Später“ in der Windows-Benachrichtigung bietet eine kürzere Auswahl." status={NOTIFICATION_SNOOZE.join(", ")} />
      </SettingsSection>
      <SettingsSection title="Geplant">
        <SettingsRow
          title={upcoming.length ? `${upcoming.length} ${upcoming.length === 1 ? "Erinnerung" : "Erinnerungen"}` : "Keine Erinnerungen geplant"}
          description={upcoming.length ? undefined : "Setze eine Erinnerung über das Menü eines Eintrags oder gib einer Aufgabe ein Fälligkeitsdatum."}
          status={
            upcoming.length > 0 && (
              <ul className="flex flex-col gap-0.5">
                {upcoming.slice(0, 5).map((e) => (
                  <li key={e.id} className="flex min-w-0 gap-2">
                    <span className="shrink-0 tabular-nums text-foreground/70">{formatReminder(e.remindAt!, now)}</span>
                    <span className="truncate">{e.title}</span>
                  </li>
                ))}
              </ul>
            )
          }
        />
      </SettingsSection>
    </SettingsPageContainer>
  );
}
