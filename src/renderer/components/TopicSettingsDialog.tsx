import { useEffect, useState, useSyncExternalStore } from "react";
import type { Topic } from "../../shared/api";
import { commit, useStore } from "../lib/store";
import { cn } from "../lib/cn";
import { Button } from "./db/button";
import { Dialog, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle, DialogDescription } from "./db/dialog";
import { Input } from "./db/input";
import { Label } from "./db/label";
import { SimpleSelect } from "./SimpleSelect";
import { TOPIC_ICONS, TopicIcon } from "./TopicIcon";

/* Which topic's settings are open (one dialog for the whole app, mounted in App). */
let openId: string | null = null;
const listeners = new Set<() => void>();
export function openTopicSettings(id: string | null) {
  openId = id;
  for (const l of listeners) l();
}
function useOpenId() {
  return useSyncExternalStore(
    (l) => (listeners.add(l), () => listeners.delete(l)),
    () => openId,
  );
}

export function TopicSettingsDialog() {
  const id = useOpenId();
  const topic = useStore((s) => (id ? s.data.topics.find((t) => t.id === id) : undefined));
  return (
    <Dialog open={!!topic} onOpenChange={(o) => !o && openTopicSettings(null)}>
      {topic && <TopicSettingsForm key={topic.id} topic={topic} />}
    </Dialog>
  );
}

function TopicSettingsForm({ topic }: { topic: Topic }) {
  const assignees = useStore((s) => s.data.assignees);
  const [name, setName] = useState(topic.name);
  const [icon, setIcon] = useState<string>(topic.icon ?? "folder");
  const [assignee, setAssignee] = useState(topic.defaultAssignee ?? "");
  useEffect(() => setName(topic.name), [topic.name]);

  function save() {
    const n = name.trim();
    if (!n) return;
    commit(`Thema „${n}“ gespeichert`, (d) => {
      const t = d.topics.find((x) => x.id === topic.id);
      if (!t) return;
      t.name = n;
      t.icon = icon === "folder" ? null : icon;
      t.defaultAssignee = assignee || null;
    });
    openTopicSettings(null);
  }

  return (
    <DialogPopup className="max-w-lg">
      <DialogHeader>
        <DialogTitle>Thema bearbeiten</DialogTitle>
        <DialogDescription>Name, Symbol und Standard-Bearbeiter für „{topic.name}“.</DialogDescription>
      </DialogHeader>
      <DialogPanel>
        <form
          className="flex flex-col gap-5"
          onSubmit={(e) => {
            e.preventDefault();
            save();
          }}
        >
          <div className="flex flex-col gap-2">
            <Label htmlFor="topic-name">Name</Label>
            <Input id="topic-name" autoFocus value={name} aria-invalid={!name.trim() || undefined} onChange={(e) => setName(e.target.value)} />
          </div>
          <div className="flex flex-col gap-2">
            <Label>Symbol</Label>
            <div className="grid grid-cols-9 gap-1">
              {Object.entries(TOPIC_ICONS).map(([key, { icon: I, label }]) => (
                <button
                  key={key}
                  type="button"
                  title={label}
                  aria-label={label}
                  aria-pressed={icon === key}
                  onClick={() => setIcon(key)}
                  className={cn(
                    "grid aspect-square cursor-pointer place-items-center rounded-lg border border-transparent text-muted-foreground outline-none hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring",
                    icon === key && "border-border bg-accent text-foreground shadow-xs/5",
                  )}
                >
                  <I className="size-4" />
                </button>
              ))}
            </div>
          </div>
          <div className="flex flex-col gap-2">
            <Label>Standard-Bearbeiter</Label>
            <SimpleSelect
              value={assignee}
              onChange={setAssignee}
              options={[{ value: "", label: "Keiner" }, ...[...new Set([...assignees, ...(topic.defaultAssignee ? [topic.defaultAssignee] : [])])].map((a) => ({ value: a, label: a }))]}
            />
            <p className="text-xs text-muted-foreground">Neue Aufgaben in diesem Thema und seinen Unterthemen bekommen diesen Bearbeiter.</p>
          </div>
          <button type="submit" hidden />
        </form>
      </DialogPanel>
      <DialogFooter>
        <span className="me-auto flex items-center gap-2 text-sm text-muted-foreground max-sm:hidden">
          <TopicIcon topic={{ icon }} className="size-4" />
          {name.trim() || "Ohne Namen"}
        </span>
        <Button variant="ghost" onClick={() => openTopicSettings(null)}>
          Abbrechen
        </Button>
        <Button disabled={!name.trim()} onClick={save}>
          Speichern
        </Button>
      </DialogFooter>
    </DialogPopup>
  );
}
