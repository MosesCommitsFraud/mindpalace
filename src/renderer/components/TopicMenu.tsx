// A topic's actions: the "…" menu in the page header and the right-click menu on the header and the sidebar rows.
import { ArchiveIcon, CheckIcon, FolderInputIcon, MoreHorizontalIcon, PencilIcon, Settings2Icon, ShapesIcon, Trash2Icon, UserRoundIcon } from "lucide-react";
import { useState } from "react";
import { archiveTopic, folderHasOpenTasks, moveTopic, setTopicDefaultAssignee, setTopicIcon, trashTopic } from "../lib/actions";
import { cn } from "../lib/cn";
import { TOPIC_ICONS } from "./TopicIcon";
import { useStore } from "../lib/store";
import { Button } from "./db/button";
import { Menu, MenuGroup, MenuGroupLabel, MenuItem, MenuPopup, MenuSeparator, MenuSub, MenuSubPopup, MenuSubTrigger, MenuTrigger, type ContextMenuState } from "./db/menu";
import { Popover, PopoverPopup, PopoverTrigger } from "./db/popover";
import { TopicPickerList } from "./TopicPicker";
import { openTopicSettings } from "./TopicSettingsDialog";

export function TopicMenu({
  topicId,
  ctx,
  onRename,
  trigger = true,
}: {
  topicId: string;
  /** Right-click state from `useContextMenu()` of the element that opens this menu. */
  ctx: ContextMenuState;
  /** Inline rename; without it "Umbenennen" opens the topic settings (name field). */
  onRename?: () => void;
  /** false: no "…" button, the menu only opens by right-click. */
  trigger?: boolean;
}) {
  const current = useStore((s) => s.data.topics.find((t) => t.id === topicId)?.defaultAssignee ?? null);
  const assignees = useStore((s) => s.data.assignees);
  const icon = useStore((s) => s.data.topics.find((t) => t.id === topicId)?.icon ?? "folder");
  // Cheap enough, and only read while the menu is open.
  const hasOpen = ctx.open && folderHasOpenTasks(topicId);
  const [moveOpen, setMoveOpen] = useState(false);
  return (
    <>
      <Menu {...ctx.menu}>
        {trigger && (
          <MenuTrigger render={<Button size="icon-sm" variant="ghost-muted" aria-label="Thema" />}>
            <MoreHorizontalIcon />
          </MenuTrigger>
        )}
        <MenuPopup align="end" className="min-w-56" {...ctx.popup}>
          <MenuItem onClick={() => openTopicSettings(topicId)}>
            <Settings2Icon />
            Einstellungen …
          </MenuItem>
          <MenuItem onClick={() => (onRename ? onRename() : openTopicSettings(topicId))}>
            <PencilIcon />
            Umbenennen
          </MenuItem>
          <MenuSub>
            <MenuSubTrigger>
              <ShapesIcon />
              Icon
            </MenuSubTrigger>
            <MenuSubPopup className="w-60">
              <div className="grid grid-cols-6 gap-0.5">
              {Object.entries(TOPIC_ICONS).map(([key, { icon: I, label }]) => (
                <MenuItem
                  key={key}
                  title={label}
                  aria-label={label}
                  onClick={() => setTopicIcon(topicId, key === "folder" ? null : key)}
                  className={cn("justify-center px-0", icon === key && "bg-accent text-foreground")}
                >
                  <I />
                </MenuItem>
              ))}
              </div>
            </MenuSubPopup>
          </MenuSub>
          <MenuItem onClick={() => setMoveOpen(true)}>
            <FolderInputIcon />
            Liegt in …
          </MenuItem>
          <MenuSub>
            <MenuSubTrigger>
              <UserRoundIcon />
              Standard-Bearbeiter
              <span className="ms-auto text-xs text-muted-foreground">{current ?? "–"}</span>
            </MenuSubTrigger>
            <MenuSubPopup>
              <MenuGroup>
                <MenuGroupLabel>Neue Aufgaben bekommen</MenuGroupLabel>
                {assignees.map((a) => (
                  <MenuItem key={a} onClick={() => setTopicDefaultAssignee(topicId, a)}>
                    {a}
                    {current === a && <CheckIcon className="ms-auto" />}
                  </MenuItem>
                ))}
              </MenuGroup>
              <MenuSeparator />
              <MenuItem onClick={() => setTopicDefaultAssignee(topicId, null)}>
                Keinen
                {!current && <CheckIcon className="ms-auto" />}
              </MenuItem>
            </MenuSubPopup>
          </MenuSub>
          <MenuSeparator />
          <MenuItem onClick={() => archiveTopic(topicId)}>
            <ArchiveIcon />
            {hasOpen ? "Gedanken & Erledigtes archivieren" : "Ordner archivieren"}
          </MenuItem>
          <MenuItem variant="destructive" onClick={() => trashTopic(topicId)}>
            <Trash2Icon />
            In den Papierkorb
          </MenuItem>
        </MenuPopup>
      </Menu>
      <Popover open={moveOpen} onOpenChange={setMoveOpen}>
        <PopoverTrigger render={<span className={trigger ? "pointer-events-none -ms-8 size-0" : "pointer-events-none size-0"} />} />
        <PopoverPopup align="end" className="w-72 p-0">
          <TopicPickerList
            allowRoot
            exclude={topicId}
            onPick={(id) => {
              moveTopic(topicId, id);
              setMoveOpen(false);
            }}
          />
        </PopoverPopup>
      </Popover>
    </>
  );
}
