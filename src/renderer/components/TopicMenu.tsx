// A topic's actions: the "…" menu in the page header and the right-click menu on the header and the sidebar rows.
import { ArchiveIcon, CheckIcon, FolderInputIcon, MoreHorizontalIcon, PencilIcon, Settings2Icon, Trash2Icon, UserRoundIcon } from "lucide-react";
import { useState } from "react";
import { archiveTopic, folderHasOpenTasks, moveTopic, setTopicDefaultAssignee, setTopicIcon, trashTopic } from "../lib/actions";
import { cn } from "../lib/cn";
import { IconPicker } from "./IconPicker";
import { TopicIcon } from "./TopicIcon";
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
  const icon = useStore((s) => s.data.topics.find((t) => t.id === topicId)?.icon ?? null);
  // Cheap enough, and only read while the menu is open.
  const hasOpen = ctx.open && folderHasOpenTasks(topicId);
  const [moveOpen, setMoveOpen] = useState(false);
  const [iconOpen, setIconOpen] = useState(false);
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
          <MenuItem onClick={() => setIconOpen(true)}>
            <TopicIcon topic={{ icon }} />
            Icon …
          </MenuItem>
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
      <Popover open={iconOpen} onOpenChange={setIconOpen}>
        <PopoverTrigger render={<span className={trigger ? "pointer-events-none -ms-1 size-0" : "pointer-events-none size-0"} />} />
        <PopoverPopup align="end" className="w-80 p-0">
          <IconPicker
            autoFocus
            value={icon}
            onPick={(key) => {
              setTopicIcon(topicId, key);
              setIconOpen(false);
            }}
          />
        </PopoverPopup>
      </Popover>
      <Popover open={moveOpen} onOpenChange={setMoveOpen}>
        {/* Zero-size anchor at the right end of the "…" button (-ms-1 cancels the row gap), so the move popover lines up with it.
            It must not pull back further: a larger negative margin made the header row overflow its column. */}
        <PopoverTrigger render={<span className={trigger ? "pointer-events-none -ms-1 size-0" : "pointer-events-none size-0"} />} />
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
