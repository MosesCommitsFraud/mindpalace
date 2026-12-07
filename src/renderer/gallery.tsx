// Visual check page for the DevBench primitives in components/db.
// Query params: ?theme=dark, ?show=menu|select|dialog|modal|tooltip|toast|popover|usage
// (usage mounts components/usage UsageSettingsPage in the settings modal frame; needs Electron's preload for data)
import { createRoot } from "react-dom/client";
import { useEffect, useState } from "react";
import {
  ArchiveIcon,
  BellIcon,
  BrainIcon,
  CheckSquareIcon,
  ChevronDownIcon,
  FolderIcon,
  InboxIcon,
  LightbulbIcon,
  MoonIcon,
  MoreHorizontalIcon,
  PaletteIcon,
  PlusIcon,
  SearchIcon,
  Settings2Icon,
  SunIcon,
  TrashIcon,
} from "lucide-react";

import "./devbench.css";
import { Alert, AlertDescription, AlertTitle } from "./components/db/alert";
import { AppModal, AppModalSplitLayout } from "./components/db/AppModal";
import { Badge } from "./components/db/badge";
import { Button, type ButtonSize, type ButtonVariant } from "./components/db/button";
import { Checkbox } from "./components/db/checkbox";
import {
  Dialog,
  DialogClose,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogPanel,
  DialogPopup,
  DialogTitle,
  DialogTrigger,
} from "./components/db/dialog";
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from "./components/db/empty";
import { Group, GroupSeparator } from "./components/db/group";
import { Input } from "./components/db/input";
import { InputGroup, InputGroupAddon, InputGroupInput } from "./components/db/input-group";
import { Kbd, KbdGroup } from "./components/db/kbd";
import { Label } from "./components/db/label";
import {
  Menu,
  MenuGroup,
  MenuGroupLabel,
  MenuItem,
  MenuPopup,
  MenuSeparator,
  MenuShortcut,
  MenuTrigger,
} from "./components/db/menu";
import { Popover, PopoverPopup, PopoverTitle, PopoverTrigger } from "./components/db/popover";
import { Select, SelectItem, SelectPopup, SelectTrigger, SelectValue } from "./components/db/select";
import { Separator } from "./components/db/separator";
import { SharedTooltipProvider } from "./components/db/shared-tooltip";
import { UsageSettingsPage } from "./components/usage";
import {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarGroup,
  SidebarGroupAction,
  SidebarGroupLabel,
  SidebarHeader,
  SidebarInset,
  SidebarMenu,
  SidebarMenuAction,
  SidebarMenuBadge,
  SidebarMenuButton,
  SidebarMenuItem,
  SidebarMenuSub,
  SidebarMenuSubButton,
  SidebarMenuSubItem,
  SidebarProvider,
  SidebarRail,
  SidebarSeparator,
  SidebarTrigger,
} from "./components/db/sidebar";
import { Spinner } from "./components/db/spinner";
import { Switch } from "./components/db/switch";
import { Textarea } from "./components/db/textarea";
import { ToastProvider, toastManager } from "./components/db/toast";
import { Toggle } from "./components/db/toggle";
import { ToggleGroup, ToggleGroupItem } from "./components/db/toggle-group";
import { Tooltip, TooltipPopup, TooltipTrigger } from "./components/db/tooltip";
import { SettingsBreadcrumb } from "./components/db/settings/SettingsBreadcrumb";
import {
  SettingResetButton,
  SettingsPageContainer,
  SettingsRow,
  SettingsSection,
} from "./components/db/settings/settingsLayout";
import { SettingsSidebarNav } from "./components/db/settings/SettingsSidebarNav";

const params = new URLSearchParams(window.location.search);
const show = params.get("show");
if (params.get("theme") === "dark") document.documentElement.classList.add("dark");

const VARIANTS: ButtonVariant[] = [
  "default",
  "secondary",
  "outline",
  "ghost",
  "ghost-muted",
  "destructive",
  "destructive-outline",
  "warning-outline",
  "link",
  "glass",
];
const SIZES: ButtonSize[] = ["micro", "xs", "compact", "sm", "default", "lg", "xl"];
const ICON_SIZES: ButtonSize[] = ["icon-micro", "icon-xs", "icon-sm", "icon", "icon-lg", "icon-xl"];

function Section({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <section className="space-y-3">
      <h2 className="text-xs font-medium text-muted-foreground uppercase tracking-wide">{title}</h2>
      {children}
    </section>
  );
}

function ThemeToggle() {
  const [dark, setDark] = useState(document.documentElement.classList.contains("dark"));
  return (
    <Button
      size="icon-sm"
      variant="ghost"
      aria-label="Theme"
      onClick={() => {
        document.documentElement.classList.toggle("dark", !dark);
        setDark(!dark);
      }}
    >
      {dark ? <SunIcon /> : <MoonIcon />}
    </Button>
  );
}

function GallerySidebar() {
  return (
    <Sidebar resizable={{ minWidth: 224, maxWidth: 420 }} data-app-sidebar="">
      <SidebarHeader>
        <div className="flex h-8 items-center gap-2 px-2 text-sm font-semibold">
          <BrainIcon className="size-4" /> Mindpalace
        </div>
      </SidebarHeader>
      <SidebarContent>
        <SidebarGroup>
          <SidebarMenu>
            <SidebarMenuItem>
              <SidebarMenuButton>
                <SearchIcon />
                <span>Suchen</span>
              </SidebarMenuButton>
            </SidebarMenuItem>
            <SidebarMenuItem>
              <SidebarMenuButton isActive>
                <InboxIcon />
                <span>Eingang</span>
              </SidebarMenuButton>
              <SidebarMenuBadge>12</SidebarMenuBadge>
            </SidebarMenuItem>
            <SidebarMenuItem>
              <SidebarMenuButton>
                <CheckSquareIcon />
                <span>Aufgaben</span>
              </SidebarMenuButton>
              <SidebarMenuBadge>3</SidebarMenuBadge>
            </SidebarMenuItem>
            <SidebarMenuItem>
              <SidebarMenuButton>
                <LightbulbIcon />
                <span>Gedanken</span>
              </SidebarMenuButton>
            </SidebarMenuItem>
          </SidebarMenu>
        </SidebarGroup>
        <SidebarSeparator />
        <SidebarGroup>
          <SidebarGroupLabel>Themen</SidebarGroupLabel>
          <SidebarGroupAction aria-label="Thema hinzufügen">
            <PlusIcon />
          </SidebarGroupAction>
          <SidebarMenu>
            <SidebarMenuItem>
              <SidebarMenuButton>
                <FolderIcon />
                <span>Arbeit</span>
              </SidebarMenuButton>
              <SidebarMenuAction showOnHover aria-label="Mehr">
                <MoreHorizontalIcon />
              </SidebarMenuAction>
              <SidebarMenuSub>
                <SidebarMenuSubItem>
                  <SidebarMenuSubButton isActive>Projekt Alpha</SidebarMenuSubButton>
                </SidebarMenuSubItem>
                <SidebarMenuSubItem>
                  <SidebarMenuSubButton>Meetings</SidebarMenuSubButton>
                </SidebarMenuSubItem>
              </SidebarMenuSub>
            </SidebarMenuItem>
            <SidebarMenuItem>
              <SidebarMenuButton>
                <FolderIcon />
                <span>Privat</span>
              </SidebarMenuButton>
            </SidebarMenuItem>
            <SidebarMenuItem>
              <SidebarMenuButton>
                <ArchiveIcon />
                <span>Archiv</span>
              </SidebarMenuButton>
            </SidebarMenuItem>
          </SidebarMenu>
        </SidebarGroup>
      </SidebarContent>
      <SidebarFooter>
        <SidebarMenu>
          <SidebarMenuItem>
            <SidebarMenuButton>
              <Settings2Icon />
              <span>Einstellungen</span>
            </SidebarMenuButton>
          </SidebarMenuItem>
        </SidebarMenu>
      </SidebarFooter>
      <SidebarRail />
    </Sidebar>
  );
}

function SettingsDemo() {
  const [sound, setSound] = useState(true);
  return (
    <SettingsSection title="Allgemein" description="Grundlegende Einstellungen.">
      <SettingsRow
        title="Benachrichtigungen"
        description="Zeigt eine Meldung, wenn eine Ausformulierung fertig ist."
        control={<Switch checked={sound} onCheckedChange={(checked) => setSound(Boolean(checked))} />}
      />
      <SettingsRow
        title="KI-Anbieter"
        description="Welcher Agent Einträge ausformuliert."
        resetAction={<SettingResetButton ariaLabel="Zurücksetzen" onClick={() => {}} />}
        control={
          <div className="w-full sm:w-40">
            <Select defaultValue="claude" items={{ claude: "Claude Code", codex: "Codex" }}>
              <SelectTrigger size="sm" className="w-full min-w-0">
                <SelectValue />
              </SelectTrigger>
              <SelectPopup align="end" alignItemWithTrigger={false}>
                <SelectItem value="claude">Claude Code</SelectItem>
                <SelectItem value="codex">Codex</SelectItem>
              </SelectPopup>
            </Select>
          </div>
        }
      />
      <SettingsRow
        title="Arbeitsordner"
        description="Hier werden Einträge gespeichert."
        control={<Input size="sm" defaultValue="C:\\Users\\me\\Mindpalace" className="sm:w-64" />}
      />
    </SettingsSection>
  );
}

function SettingsModalDemo({ open, onClose }: { open: boolean; onClose: () => void }) {
  const [active, setActive] = useState("general");
  return (
    <AppModal open={open} onClose={onClose} label="Einstellungen">
      <AppModalSplitLayout
        nav={
          <SettingsSidebarNav
            activeId={active}
            onSelect={setActive}
            groups={[
              {
                heading: "App",
                items: [
                  { id: "general", label: "Allgemein", icon: Settings2Icon },
                  { id: "appearance", label: "Darstellung", icon: PaletteIcon },
                  { id: "notifications", label: "Benachrichtigungen", icon: BellIcon },
                ],
              },
              {
                heading: "KI",
                items: [{ id: "providers", label: "Anbieter", icon: BrainIcon }],
              },
            ]}
          />
        }
        header={<SettingsBreadcrumb section="Allgemein" />}
      >
        <SettingsPageContainer>
          <SettingsDemo />
        </SettingsPageContainer>
      </AppModalSplitLayout>
    </AppModal>
  );
}

function UsageModalDemo() {
  return (
    <AppModal open onClose={() => {}} label="Einstellungen">
      <AppModalSplitLayout
        nav={
          <SettingsSidebarNav
            activeId="usage"
            onSelect={() => {}}
            groups={[
              {
                heading: "App",
                items: [
                  { id: "general", label: "Allgemein", icon: Settings2Icon },
                  { id: "providers", label: "Provider", icon: BrainIcon },
                  { id: "usage", label: "Nutzung", icon: InboxIcon },
                ],
              },
            ]}
          />
        }
        header={<SettingsBreadcrumb section="Nutzung" />}
      >
        <UsageSettingsPage />
      </AppModalSplitLayout>
    </AppModal>
  );
}

function Gallery() {
  const [modalOpen, setModalOpen] = useState(show === "modal");
  useEffect(() => {
    if (show === "toast") {
      toastManager.add({ type: "success", title: "Gespeichert", description: "Eintrag wurde ausformuliert." });
      toastManager.add({ type: "error", title: "Fehler", description: "Claude Code ist nicht erreichbar." });
    }
  }, []);

  return (
    <SidebarProvider className="h-dvh! min-h-0!">
      <GallerySidebar />
      <SidebarInset className="min-h-0 overflow-y-auto">
        <header className="flex h-12 shrink-0 items-center gap-2 border-b px-3">
          <SidebarTrigger />
          <span className="text-sm font-medium">DevBench UI Gallery</span>
          <div className="ms-auto flex items-center gap-1">
            <ThemeToggle />
            <Button size="sm" variant="outline" onClick={() => setModalOpen(true)}>
              <Settings2Icon /> Einstellungen
            </Button>
          </div>
        </header>
        <div className="mx-auto flex w-full max-w-5xl flex-col gap-8 px-6 py-6">
          <Section title="Button variants">
            <div className="flex flex-wrap items-center gap-2">
              {VARIANTS.map((variant) => (
                <Button key={variant} variant={variant}>
                  {variant}
                </Button>
              ))}
              <Button disabled>disabled</Button>
            </div>
          </Section>
          <Section title="Button sizes">
            <div className="flex flex-wrap items-center gap-2">
              {SIZES.map((size) => (
                <Button key={size} size={size} variant="outline">
                  <PlusIcon /> {size}
                </Button>
              ))}
              {ICON_SIZES.map((size) => (
                <Button key={size} size={size} variant="outline" aria-label={size}>
                  <PlusIcon />
                </Button>
              ))}
            </div>
          </Section>
          <Section title="Inputs">
            <div className="grid grid-cols-2 gap-4">
              <div className="space-y-2">
                <Label>Titel</Label>
                <Input placeholder="Neuer Gedanke…" />
                <Input size="sm" placeholder="Klein" />
                <InputGroup>
                  <InputGroupAddon>
                    <SearchIcon />
                  </InputGroupAddon>
                  <InputGroupInput placeholder="Suchen" />
                  <InputGroupAddon align="inline-end">
                    <KbdGroup>
                      <Kbd>Ctrl</Kbd>
                      <Kbd>K</Kbd>
                    </KbdGroup>
                  </InputGroupAddon>
                </InputGroup>
              </div>
              <Textarea placeholder="Notiz…" />
            </div>
          </Section>
          <Section title="Toggles">
            <div className="flex flex-wrap items-center gap-4">
              <Switch defaultChecked />
              <Switch />
              <Label className="gap-2">
                <Checkbox defaultChecked /> Erledigt
              </Label>
              <Label className="gap-2">
                <Checkbox /> Offen
              </Label>
              <Toggle aria-label="Toggle">
                <BellIcon />
              </Toggle>
              <ToggleGroup defaultValue={["list"]} variant="outline">
                <ToggleGroupItem value="list">Liste</ToggleGroupItem>
                <ToggleGroupItem value="board">Board</ToggleGroupItem>
                <ToggleGroupItem value="cal">Kalender</ToggleGroupItem>
              </ToggleGroup>
              <Group>
                <Button variant="outline" size="sm">
                  Links
                </Button>
                <GroupSeparator />
                <Button variant="outline" size="sm">
                  Rechts
                </Button>
              </Group>
              <Spinner />
            </div>
          </Section>
          <Section title="Popups">
            <div className="flex flex-wrap items-center gap-2">
              <Select
                defaultValue="todo"
                defaultOpen={show === "select"}
                items={{ todo: "Aufgabe", idea: "Gedanke", topic: "Thema" }}
              >
                <SelectTrigger className="w-44">
                  <SelectValue />
                </SelectTrigger>
                <SelectPopup>
                  <SelectItem value="todo">Aufgabe</SelectItem>
                  <SelectItem value="idea">Gedanke</SelectItem>
                  <SelectItem value="topic">Thema</SelectItem>
                </SelectPopup>
              </Select>
              <Menu defaultOpen={show === "menu"}>
                <MenuTrigger render={<Button variant="outline" />}>
                  Aktionen <ChevronDownIcon />
                </MenuTrigger>
                <MenuPopup align="start">
                  <MenuGroup>
                    <MenuGroupLabel>Eintrag</MenuGroupLabel>
                    <MenuItem>
                      <LightbulbIcon /> Ausformulieren <MenuShortcut>Ctrl+E</MenuShortcut>
                    </MenuItem>
                    <MenuItem>
                      <ArchiveIcon /> Archivieren
                    </MenuItem>
                  </MenuGroup>
                  <MenuSeparator />
                  <MenuItem variant="destructive">
                    <TrashIcon /> Löschen
                  </MenuItem>
                </MenuPopup>
              </Menu>
              <Dialog defaultOpen={show === "dialog"}>
                <DialogTrigger render={<Button variant="outline" />}>Dialog</DialogTrigger>
                <DialogPopup>
                  <DialogHeader>
                    <DialogTitle>Thema löschen?</DialogTitle>
                    <DialogDescription>
                      Alle Einträge in diesem Thema werden in den Eingang verschoben.
                    </DialogDescription>
                  </DialogHeader>
                  <DialogPanel>
                    <Input placeholder="Name zur Bestätigung" />
                  </DialogPanel>
                  <DialogFooter>
                    <DialogClose render={<Button variant="ghost" />}>Abbrechen</DialogClose>
                    <Button variant="destructive">Löschen</Button>
                  </DialogFooter>
                </DialogPopup>
              </Dialog>
              <Popover defaultOpen={show === "popover"}>
                <PopoverTrigger render={<Button variant="outline" />}>Popover</PopoverTrigger>
                <PopoverPopup>
                  <PopoverTitle>Hinweis</PopoverTitle>
                  <p className="text-sm text-muted-foreground">Ein Popover mit Text.</p>
                </PopoverPopup>
              </Popover>
              <Tooltip defaultOpen={show === "tooltip"}>
                <TooltipTrigger render={<Button variant="outline" />}>Tooltip</TooltipTrigger>
                <TooltipPopup>Neuer Eintrag (Ctrl+N)</TooltipPopup>
              </Tooltip>
            </div>
          </Section>
          <Section title="Badges & Kbd">
            <div className="flex flex-wrap items-center gap-2">
              {(
                ["default", "secondary", "outline", "info", "success", "warning", "error", "destructive"] as const
              ).map((variant) => (
                <Badge key={variant} variant={variant}>
                  {variant}
                </Badge>
              ))}
              <Separator orientation="vertical" className="h-4" />
              <KbdGroup>
                <Kbd>Ctrl</Kbd>
                <Kbd>Shift</Kbd>
                <Kbd>P</Kbd>
              </KbdGroup>
            </div>
          </Section>
          <Section title="Alerts">
            <div className="grid grid-cols-2 gap-3">
              <Alert>
                <LightbulbIcon />
                <AlertTitle>Tipp</AlertTitle>
                <AlertDescription>Mit Ctrl+N erfasst du schnell einen Gedanken.</AlertDescription>
              </Alert>
              <Alert variant="warning">
                <BellIcon />
                <AlertTitle>Achtung</AlertTitle>
                <AlertDescription>Codex ist nicht angemeldet.</AlertDescription>
              </Alert>
            </div>
          </Section>
          <Section title="Settings">
            <SettingsDemo />
          </Section>
          <Section title="Empty">
            <Empty className="rounded-xl border">
              <EmptyHeader>
                <EmptyMedia variant="icon">
                  <InboxIcon />
                </EmptyMedia>
                <EmptyTitle>Nichts im Eingang</EmptyTitle>
                <EmptyDescription>Neue Gedanken landen hier.</EmptyDescription>
              </EmptyHeader>
            </Empty>
          </Section>
        </div>
      </SidebarInset>
      <SettingsModalDemo open={modalOpen} onClose={() => setModalOpen(false)} />
    </SidebarProvider>
  );
}

createRoot(document.getElementById("root")!).render(
  <ToastProvider>
    <SharedTooltipProvider>
      {show === "usage" ? <UsageModalDemo /> : <Gallery />}
    </SharedTooltipProvider>
  </ToastProvider>,
);
