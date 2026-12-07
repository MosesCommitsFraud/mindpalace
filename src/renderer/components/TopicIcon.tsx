import {
  BeakerIcon,
  BookOpenIcon,
  BotIcon,
  BriefcaseIcon,
  BugIcon,
  BuildingIcon,
  CalendarIcon,
  CarIcon,
  CodeIcon,
  CogIcon,
  CpuIcon,
  DatabaseIcon,
  FileTextIcon,
  FlagIcon,
  FlaskConicalIcon,
  FolderIcon,
  FolderOpenIcon,
  GlobeIcon,
  GraduationCapIcon,
  HeartIcon,
  HomeIcon,
  LightbulbIcon,
  type LucideIcon,
  MailIcon,
  MegaphoneIcon,
  PaletteIcon,
  PlaneIcon,
  RocketIcon,
  ServerIcon,
  ShieldIcon,
  ShoppingCartIcon,
  StarIcon,
  TargetIcon,
  UsersIcon,
  WalletIcon,
  WrenchIcon,
  ZapIcon,
} from "lucide-react";
import type { Topic } from "../../shared/api";
import { derived } from "../lib/derive";
import { useStore } from "../lib/store";

/** Icons a topic can use (Themen-Einstellungen). Keys are stored in Topic.icon. */
export const TOPIC_ICONS: Record<string, { icon: LucideIcon; label: string }> = {
  folder: { icon: FolderIcon, label: "Ordner" },
  briefcase: { icon: BriefcaseIcon, label: "Arbeit" },
  users: { icon: UsersIcon, label: "Team" },
  target: { icon: TargetIcon, label: "Ziel" },
  rocket: { icon: RocketIcon, label: "Projekt" },
  lightbulb: { icon: LightbulbIcon, label: "Idee" },
  star: { icon: StarIcon, label: "Wichtig" },
  flag: { icon: FlagIcon, label: "Meilenstein" },
  calendar: { icon: CalendarIcon, label: "Termine" },
  mail: { icon: MailIcon, label: "Kommunikation" },
  megaphone: { icon: MegaphoneIcon, label: "Marketing" },
  wallet: { icon: WalletIcon, label: "Finanzen" },
  cart: { icon: ShoppingCartIcon, label: "Einkauf" },
  building: { icon: BuildingIcon, label: "Firma" },
  home: { icon: HomeIcon, label: "Privat" },
  heart: { icon: HeartIcon, label: "Gesundheit" },
  graduation: { icon: GraduationCapIcon, label: "Lernen" },
  book: { icon: BookOpenIcon, label: "Wissen" },
  file: { icon: FileTextIcon, label: "Dokumente" },
  code: { icon: CodeIcon, label: "Code" },
  bug: { icon: BugIcon, label: "Fehler" },
  server: { icon: ServerIcon, label: "Server" },
  database: { icon: DatabaseIcon, label: "Daten" },
  cpu: { icon: CpuIcon, label: "Hardware" },
  bot: { icon: BotIcon, label: "KI" },
  cog: { icon: CogIcon, label: "Technik" },
  wrench: { icon: WrenchIcon, label: "Wartung" },
  zap: { icon: ZapIcon, label: "Schnell" },
  shield: { icon: ShieldIcon, label: "Sicherheit" },
  flask: { icon: FlaskConicalIcon, label: "Forschung" },
  beaker: { icon: BeakerIcon, label: "Experiment" },
  globe: { icon: GlobeIcon, label: "Web" },
  palette: { icon: PaletteIcon, label: "Design" },
  car: { icon: CarIcon, label: "Fahrzeug" },
  plane: { icon: PlaneIcon, label: "Reise" },
};

export function TopicIcon({ topic, open, className, style }: { topic: Pick<Topic, "icon"> | undefined; open?: boolean; className?: string; style?: React.CSSProperties }) {
  const custom = topic?.icon ? TOPIC_ICONS[topic.icon] : undefined;
  const Icon = custom && topic?.icon !== "folder" ? custom.icon : open ? FolderOpenIcon : FolderIcon;
  return <Icon className={className} style={style} aria-hidden />;
}

/* ---------------- topic colors ---------------- */

/** Hues a theme can get: spread around the wheel, the same family as the people colors. */
const TOPIC_HUES = [250, 160, 30, 300, 195, 345, 95, 275, 60, 215];

/** A theme's hue, derived from its top-level theme, so a theme and all its subfolders read as one color. */
export function topicHue(rootId: string): number {
  let h = 0;
  for (const ch of rootId) h = (h * 31 + ch.charCodeAt(0)) >>> 0;
  return TOPIC_HUES[h % TOPIC_HUES.length];
}

/** Hue of the theme a topic belongs to; null for "Unsortiert" (no topic). */
export function useTopicHue(topicId: string | null | undefined): number | null {
  const data = useStore((s) => s.data);
  if (!topicId) return null;
  const idx = derived(data).idx;
  let cur = idx.byId.get(topicId);
  const seen = new Set<string>();
  while (cur?.parentId && idx.byId.has(cur.parentId) && !seen.has(cur.id)) {
    seen.add(cur.id);
    cur = idx.byId.get(cur.parentId);
  }
  return cur ? topicHue(cur.id) : null;
}

/** Inline style that hands the hue to the TOPIC_* classes. */
export const hueStyle = (hue: number | null): React.CSSProperties | undefined => (hue === null ? undefined : ({ ["--hue" as string]: hue } as React.CSSProperties));

/** Icon stroke in the theme color. */
export const TOPIC_ICON_TINT = "text-[oklch(0.62_0.14_var(--hue))] dark:text-[oklch(0.76_0.12_var(--hue))]";
/** Small tile / chip: light tint, colored border and text. */
export const TOPIC_TILE_TINT =
  "border-[oklch(0.88_0.05_var(--hue))] bg-[oklch(0.96_0.03_var(--hue))] text-[oklch(0.5_0.13_var(--hue))] dark:border-[oklch(0.42_0.07_var(--hue))] dark:bg-[oklch(0.3_0.05_var(--hue))] dark:text-[oklch(0.84_0.09_var(--hue))]";
