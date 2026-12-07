// All Lucide icons plus their search tags. Loaded lazily (see TopicIcon.tsx loadIconCatalog), so the ~1700 icons
// and the tag list only land in their own chunk instead of the main bundle.
import { icons, type LucideIcon } from "lucide-react";
import tags from "./lucideTags.json";

const TAGS = tags as Record<string, string[]>;

/** Every icon name in kebab-case (the form stored in Topic.icon), alphabetical. */
export const ICON_NAMES: string[] = Object.keys(TAGS).sort();

const pascal = (kebab: string) =>
  kebab
    .split("-")
    .map((p) => (p ? p[0].toUpperCase() + p.slice(1) : p))
    .join("");

export function iconByName(kebab: string): LucideIcon | undefined {
  return (icons as Record<string, LucideIcon>)[pascal(kebab)];
}

const fold = (s: string) => s.toLowerCase().replace(/ä/g, "a").replace(/ö/g, "o").replace(/ü/g, "u").replace(/ß/g, "ss");

/** German search words → English Lucide names/tags. Matched by prefix, so "fahr" finds "Fahrrad" and "Fahrzeug". */
const DE: Record<string, string[]> = {
  arbeit: ["briefcase", "work"], job: ["briefcase"], buero: ["building", "office", "briefcase"], büro: ["building", "office"],
  firma: ["building", "factory", "company"], fabrik: ["factory"], werk: ["factory", "wrench"], kunde: ["user", "handshake", "customer"],
  team: ["users", "group"], gruppe: ["users", "group"], person: ["user"], mensch: ["user", "person"], leute: ["users"], kollege: ["users"],
  ziel: ["target", "goal", "flag"], projekt: ["rocket", "folder-kanban", "kanban"], idee: ["lightbulb", "idea"], gedanke: ["brain", "lightbulb", "thought"],
  gehirn: ["brain"], wichtig: ["star", "alert", "important"], stern: ["star"], favorit: ["star", "heart"], meilenstein: ["flag", "milestone"], flagge: ["flag"],
  termin: ["calendar", "clock"], kalender: ["calendar"], datum: ["calendar"], uhr: ["clock", "watch", "timer"], zeit: ["clock", "time", "timer", "hourglass"],
  frist: ["alarm", "clock", "hourglass"], wecker: ["alarm-clock"], erinnerung: ["bell", "alarm"], glocke: ["bell"],
  mail: ["mail"], email: ["mail"], brief: ["mail", "envelope"], post: ["mail", "package"], nachricht: ["message", "chat"], chat: ["message"],
  kommunikation: ["message", "mail", "phone"], telefon: ["phone"], handy: ["smartphone", "phone"], anruf: ["phone"], marketing: ["megaphone"],
  werbung: ["megaphone", "advert"], ankundigung: ["megaphone"], präsentation: ["presentation"], vortrag: ["presentation"],
  geld: ["wallet", "banknote", "coins", "money", "euro"], finanzen: ["wallet", "banknote", "chart", "money"], bank: ["landmark", "bank"], euro: ["euro"],
  rechnung: ["receipt", "invoice"], quittung: ["receipt"], kosten: ["euro", "money", "coins"], budget: ["wallet", "piggy-bank"], sparen: ["piggy-bank"],
  einkauf: ["shopping-cart", "shopping-bag", "store"], einkaufen: ["shopping-cart"], laden: ["store", "shop"], geschaft: ["store", "briefcase"],
  verkauf: ["tag", "store", "sale"], preis: ["tag", "euro"], paket: ["package", "box"], lieferung: ["truck", "package", "delivery"], versand: ["truck", "package"],
  lager: ["warehouse", "package", "boxes"], kiste: ["box", "package"], haus: ["house", "home"], zuhause: ["house", "home"], privat: ["house", "lock", "home"],
  wohnung: ["house", "building", "home"], familie: ["users", "baby", "family", "heart"], kind: ["baby", "child"], baby: ["baby"],
  gesundheit: ["heart", "heart-pulse", "stethoscope", "health"], arzt: ["stethoscope", "medical", "hospital"], medizin: ["pill", "medical", "syringe"],
  krankenhaus: ["hospital"], sport: ["dumbbell", "bike", "trophy", "fitness"], fitness: ["dumbbell"], laufen: ["footprints", "run"], essen: ["utensils", "food", "pizza", "apple"],
  kochen: ["chef-hat", "cooking", "utensils"], rezept: ["chef-hat", "book", "recipe"], trinken: ["cup", "coffee", "wine", "beer"], kaffee: ["coffee"],
  lernen: ["graduation-cap", "book", "school", "education"], schule: ["school", "graduation-cap"], studium: ["graduation-cap"], uni: ["graduation-cap", "school"],
  wissen: ["book", "brain", "library"], buch: ["book"], bucher: ["book", "library"], bibliothek: ["library"], lesen: ["book-open", "glasses"],
  dokument: ["file", "document"], datei: ["file"], ordner: ["folder"], akte: ["folder", "archive"], archiv: ["archive"], notiz: ["notebook", "sticky-note", "note", "pen"],
  schreiben: ["pen", "pencil", "write"], stift: ["pen", "pencil"], liste: ["list", "checklist"], aufgabe: ["check", "list-todo", "task", "clipboard"],
  vertrag: ["file-signature", "signature", "handshake", "contract"], recht: ["scale", "gavel", "law"], gesetz: ["scale", "gavel", "law"], gericht: ["gavel", "scale"],
  programm: ["code", "terminal"], software: ["code", "app"], entwicklung: ["code", "git"], fehler: ["bug", "alert", "error"], problem: ["bug", "alert", "triangle-alert"],
  warnung: ["triangle-alert", "alert", "warning"], server: ["server"], daten: ["database", "data", "chart"], datenbank: ["database"], netzwerk: ["network", "wifi"],
  internet: ["globe", "wifi", "web"], web: ["globe"], computer: ["monitor", "laptop", "pc"], rechner: ["monitor", "calculator"], laptop: ["laptop"],
  bildschirm: ["monitor", "screen"], hardware: ["cpu", "hard-drive", "chip"], chip: ["cpu", "microchip"], strom: ["zap", "plug", "battery", "power"],
  energie: ["zap", "battery", "power"], batterie: ["battery"], ki: ["bot", "sparkles", "brain", "ai"], roboter: ["bot"], automatisierung: ["bot", "workflow", "cog"],
  technik: ["cog", "settings", "wrench"], einstellung: ["settings", "cog", "sliders"], werkzeug: ["wrench", "hammer", "tool"], wartung: ["wrench", "tool"],
  reparatur: ["wrench", "hammer"], hammer: ["hammer"], bau: ["hammer", "construction", "hard-hat", "building"], baustelle: ["construction", "hard-hat"],
  sicherheit: ["shield", "lock", "security"], schloss: ["lock"], schlussel: ["key"], passwort: ["key", "lock", "password"], schutz: ["shield"],
  forschung: ["flask", "microscope", "science"], wissenschaft: ["flask", "atom", "microscope"], labor: ["flask", "beaker", "lab"], experiment: ["beaker", "flask", "test"],
  test: ["flask", "test", "check"], qualitat: ["badge-check", "award", "check"], messung: ["ruler", "gauge", "measure"], messen: ["ruler", "gauge"],
  design: ["palette", "pen-tool", "brush"], farbe: ["palette", "paint"], kunst: ["palette", "brush", "art"], bild: ["image", "picture", "photo"], foto: ["camera", "image"],
  kamera: ["camera"], video: ["video", "film"], film: ["film", "clapperboard"], musik: ["music", "headphones"], audio: ["audio", "mic", "headphones"], mikrofon: ["mic"],
  spiel: ["gamepad", "dice", "game"], freizeit: ["gamepad", "tent", "palmtree"], urlaub: ["palmtree", "plane", "luggage", "vacation"], reise: ["plane", "luggage", "travel", "map"],
  flug: ["plane"], flugzeug: ["plane"], auto: ["car"], fahrzeug: ["car", "truck", "vehicle"], fahrrad: ["bike", "bicycle"], bus: ["bus"], zug: ["train"], bahn: ["train", "tram"],
  schiff: ["ship"], boot: ["sailboat", "ship"], lkw: ["truck"], verkehr: ["car", "traffic"], karte: ["map", "card"], ort: ["map-pin", "location"], standort: ["map-pin", "location"],
  welt: ["globe", "earth", "world"], erde: ["earth", "globe"], natur: ["leaf", "tree", "mountain", "nature"], pflanze: ["leaf", "sprout", "plant", "flower"], blume: ["flower"],
  baum: ["tree"], garten: ["shovel", "flower", "sprout", "garden"], tier: ["dog", "cat", "rabbit", "paw", "animal"], hund: ["dog"], katze: ["cat"], vogel: ["bird"], fisch: ["fish"],
  wetter: ["cloud", "sun", "weather"], sonne: ["sun"], regen: ["cloud-rain", "umbrella"], schnee: ["snowflake"], wolke: ["cloud"], cloud: ["cloud"], feuer: ["flame", "fire"],
  wasser: ["droplet", "waves", "water"], berg: ["mountain"], meer: ["waves", "anchor"], mond: ["moon"], nacht: ["moon"], licht: ["lightbulb", "sun", "lamp"], lampe: ["lamp"],
  herz: ["heart"], liebe: ["heart"], freund: ["users", "heart", "handshake"], geschenk: ["gift"], feier: ["party-popper", "cake", "celebration"], party: ["party-popper"],
  geburtstag: ["cake", "gift"], kuchen: ["cake"], erfolg: ["trophy", "award", "medal"], preisverleihung: ["trophy"], pokal: ["trophy"], auszeichnung: ["award", "medal"],
  schnell: ["zap", "rocket", "fast"], blitz: ["zap"], start: ["rocket", "play"], wachstum: ["trending-up", "sprout", "chart"], statistik: ["chart", "bar-chart"],
  diagramm: ["chart"], bericht: ["file-text", "chart", "report"], analyse: ["chart", "search", "analytics"], suche: ["search"], lupe: ["search"],
  frage: ["help", "circle-help", "question"], hilfe: ["help", "life-buoy", "lifebuoy"], info: ["info"], ziele: ["target"], plan: ["map", "calendar", "clipboard-list"],
  strategie: ["chess", "target", "map"], verhandlung: ["handshake"], vertrieb: ["handshake", "trending-up", "sales"], einkaufswagen: ["shopping-cart"],
  personal: ["users", "id-card"], bewerbung: ["file-user", "user", "id-card"], ausweis: ["id-card"], sprache: ["languages", "message"], ubersetzung: ["languages"],
  stadt: ["building", "city", "landmark"], gebaude: ["building"], schloss_: ["castle"], kirche: ["church"], kreuz: ["cross"], zelt: ["tent"], camping: ["tent"],
  kleidung: ["shirt"], mode: ["shirt"], schuh: ["footprints"], brille: ["glasses"], auge: ["eye"], ohr: ["ear"], hand: ["hand"], daumen: ["thumbs-up"],
  stern_: ["star"], krone: ["crown"], diamant: ["gem", "diamond"], schmuck: ["gem"], muell: ["trash"], müll: ["trash"], papierkorb: ["trash"], loschen: ["trash", "delete"],
  verbindung: ["link", "plug", "connection"], link: ["link"], teilen: ["share"], upload: ["upload"], download: ["download"], speichern: ["save", "hard-drive"],
  drucker: ["printer"], drucken: ["printer"], scanner: ["scan"], pfeil: ["arrow"], richtung: ["compass", "arrow", "navigation"], kompass: ["compass"],
  anker: ["anchor"], schiene: ["train"], tankstelle: ["fuel"], tanken: ["fuel"], parken: ["parking", "circle-parking"], strasse: ["road", "route"], route: ["route"],
  wurfel: ["dice", "box"], puzzle: ["puzzle"], baustein: ["blocks", "puzzle", "box"], modul: ["blocks", "package", "box"], schicht: ["layers"], ebene: ["layers"],
  kreis: ["circle"], quadrat: ["square"], dreieck: ["triangle"], form: ["shapes"], formen: ["shapes"], raster: ["grid"], tabelle: ["table", "sheet"], kanban: ["kanban"],
};
const DE_FOLDED = Object.entries(DE).map(([k, v]) => [fold(k.replace(/_$/, "")), v] as const);

/** English terms a (German or English) search word stands for. */
function expand(term: string): string[] {
  const out = new Set([term]);
  if (term.length >= 3) for (const [k, v] of DE_FOLDED) if (k.startsWith(term)) for (const e of v) out.add(e);
  return [...out];
}

function scoreTerm(name: string, words: string[], tagList: string[], terms: string[]): number {
  let best = 0;
  for (const e of terms) {
    if (name === e) best = Math.max(best, 100);
    else if (words[0] === e) best = Math.max(best, 85);
    else if (words.includes(e)) best = Math.max(best, 80);
    else if (name.startsWith(e)) best = Math.max(best, 60);
    else if (name.includes(e)) best = Math.max(best, 40);
    else
      for (const t of tagList) {
        if (t === e) best = Math.max(best, 50);
        else if (t.startsWith(e) || t.includes(" " + e)) best = Math.max(best, 25);
        else if (e.length >= 4 && t.includes(e)) best = Math.max(best, 10);
      }
  }
  return best;
}

/**
 * Icon names matching a search, best first. Every word must match (name, Lucide tag or a German word for it).
 * `extra` adds labels of our own per icon name (the German quick-pick labels).
 */
export function searchIcons(query: string, extra: Record<string, string> = {}): string[] {
  const terms = fold(query).trim().split(/\s+/).filter(Boolean);
  if (!terms.length) return ICON_NAMES;
  const expanded = terms.map(expand);
  const hits: { name: string; score: number }[] = [];
  for (const name of ICON_NAMES) {
    const words = name.split("-");
    const tagList = (TAGS[name] ?? []).map(fold);
    const label = extra[name] ? fold(extra[name]) : "";
    let total = 0;
    for (let i = 0; i < terms.length; i++) {
      let s = scoreTerm(name, words, tagList, expanded[i]);
      if (label && label.startsWith(terms[i])) s = Math.max(s, 90);
      if (!s) {
        total = 0;
        break;
      }
      total += s;
    }
    if (total) hits.push({ name, score: total });
  }
  return hits.sort((a, b) => b.score - a.score || a.name.length - b.name.length || a.name.localeCompare(b.name)).map((h) => h.name);
}
