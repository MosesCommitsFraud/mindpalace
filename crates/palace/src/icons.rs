//! Icon catalog (lib/iconCatalog.ts): every Lucide icon with its search tags (vendored lucide-static tags) and
//! German search words, so "fahr" finds "bike" and "car".

use std::collections::HashMap;
use std::sync::OnceLock;

const TAGS_JSON: &str = include_str!("lucide_tags.json");

/// German search words → English Lucide names/tags, matched by prefix.
const DE: &[(&str, &[&str])] = &[
    ("arbeit", &["briefcase", "work"]),
    ("job", &["briefcase"]),
    ("buero", &["building", "office", "briefcase"]),
    ("büro", &["building", "office"]),
    ("firma", &["building", "factory", "company"]),
    ("fabrik", &["factory"]),
    ("werk", &["factory", "wrench"]),
    ("kunde", &["user", "handshake", "customer"]),
    ("team", &["users", "group"]),
    ("gruppe", &["users", "group"]),
    ("person", &["user"]),
    ("mensch", &["user", "person"]),
    ("leute", &["users"]),
    ("kollege", &["users"]),
    ("ziel", &["target", "goal", "flag"]),
    ("projekt", &["rocket", "folder-kanban", "kanban"]),
    ("idee", &["lightbulb", "idea"]),
    ("gedanke", &["brain", "lightbulb", "thought"]),
    ("gehirn", &["brain"]),
    ("wichtig", &["star", "alert", "important"]),
    ("stern", &["star"]),
    ("favorit", &["star", "heart"]),
    ("meilenstein", &["flag", "milestone"]),
    ("flagge", &["flag"]),
    ("termin", &["calendar", "clock"]),
    ("kalender", &["calendar"]),
    ("datum", &["calendar"]),
    ("uhr", &["clock", "watch", "timer"]),
    ("zeit", &["clock", "time", "timer", "hourglass"]),
    ("frist", &["alarm", "clock", "hourglass"]),
    ("wecker", &["alarm-clock"]),
    ("erinnerung", &["bell", "alarm"]),
    ("glocke", &["bell"]),
    ("mail", &["mail"]),
    ("email", &["mail"]),
    ("brief", &["mail", "envelope"]),
    ("post", &["mail", "package"]),
    ("nachricht", &["message", "chat"]),
    ("chat", &["message"]),
    ("kommunikation", &["message", "mail", "phone"]),
    ("telefon", &["phone"]),
    ("handy", &["smartphone", "phone"]),
    ("anruf", &["phone"]),
    ("marketing", &["megaphone"]),
    ("werbung", &["megaphone", "advert"]),
    ("ankundigung", &["megaphone"]),
    ("präsentation", &["presentation"]),
    ("vortrag", &["presentation"]),
    ("geld", &["wallet", "banknote", "coins", "money", "euro"]),
    ("finanzen", &["wallet", "banknote", "chart", "money"]),
    ("bank", &["landmark", "bank"]),
    ("euro", &["euro"]),
    ("rechnung", &["receipt", "invoice"]),
    ("quittung", &["receipt"]),
    ("kosten", &["euro", "money", "coins"]),
    ("budget", &["wallet", "piggy-bank"]),
    ("sparen", &["piggy-bank"]),
    ("einkauf", &["shopping-cart", "shopping-bag", "store"]),
    ("einkaufen", &["shopping-cart"]),
    ("laden", &["store", "shop"]),
    ("geschaft", &["store", "briefcase"]),
    ("verkauf", &["tag", "store", "sale"]),
    ("preis", &["tag", "euro"]),
    ("paket", &["package", "box"]),
    ("lieferung", &["truck", "package", "delivery"]),
    ("versand", &["truck", "package"]),
    ("lager", &["warehouse", "package", "boxes"]),
    ("kiste", &["box", "package"]),
    ("haus", &["house", "home"]),
    ("zuhause", &["house", "home"]),
    ("privat", &["house", "lock", "home"]),
    ("wohnung", &["house", "building", "home"]),
    ("familie", &["users", "baby", "family", "heart"]),
    ("kind", &["baby", "child"]),
    ("baby", &["baby"]),
    ("gesundheit", &["heart", "heart-pulse", "stethoscope", "health"]),
    ("arzt", &["stethoscope", "medical", "hospital"]),
    ("medizin", &["pill", "medical", "syringe"]),
    ("krankenhaus", &["hospital"]),
    ("sport", &["dumbbell", "bike", "trophy", "fitness"]),
    ("fitness", &["dumbbell"]),
    ("laufen", &["footprints", "run"]),
    ("essen", &["utensils", "food", "pizza", "apple"]),
    ("kochen", &["chef-hat", "cooking", "utensils"]),
    ("rezept", &["chef-hat", "book", "recipe"]),
    ("trinken", &["cup", "coffee", "wine", "beer"]),
    ("kaffee", &["coffee"]),
    ("lernen", &["graduation-cap", "book", "school", "education"]),
    ("schule", &["school", "graduation-cap"]),
    ("studium", &["graduation-cap"]),
    ("uni", &["graduation-cap", "school"]),
    ("wissen", &["book", "brain", "library"]),
    ("buch", &["book"]),
    ("bucher", &["book", "library"]),
    ("bibliothek", &["library"]),
    ("lesen", &["book-open", "glasses"]),
    ("dokument", &["file", "document"]),
    ("datei", &["file"]),
    ("ordner", &["folder"]),
    ("akte", &["folder", "archive"]),
    ("archiv", &["archive"]),
    ("notiz", &["notebook", "sticky-note", "note", "pen"]),
    ("schreiben", &["pen", "pencil", "write"]),
    ("stift", &["pen", "pencil"]),
    ("liste", &["list", "checklist"]),
    ("aufgabe", &["check", "list-todo", "task", "clipboard"]),
    ("vertrag", &["file-signature", "signature", "handshake", "contract"]),
    ("recht", &["scale", "gavel", "law"]),
    ("gesetz", &["scale", "gavel", "law"]),
    ("gericht", &["gavel", "scale"]),
    ("programm", &["code", "terminal"]),
    ("software", &["code", "app"]),
    ("entwicklung", &["code", "git"]),
    ("fehler", &["bug", "alert", "error"]),
    ("problem", &["bug", "alert", "triangle-alert"]),
    ("warnung", &["triangle-alert", "alert", "warning"]),
    ("server", &["server"]),
    ("daten", &["database", "data", "chart"]),
    ("datenbank", &["database"]),
    ("netzwerk", &["network", "wifi"]),
    ("internet", &["globe", "wifi", "web"]),
    ("web", &["globe"]),
    ("computer", &["monitor", "laptop", "pc"]),
    ("rechner", &["monitor", "calculator"]),
    ("laptop", &["laptop"]),
    ("bildschirm", &["monitor", "screen"]),
    ("hardware", &["cpu", "hard-drive", "chip"]),
    ("chip", &["cpu", "microchip"]),
    ("strom", &["zap", "plug", "battery", "power"]),
    ("energie", &["zap", "battery", "power"]),
    ("batterie", &["battery"]),
    ("ki", &["bot", "sparkles", "brain", "ai"]),
    ("roboter", &["bot"]),
    ("automatisierung", &["bot", "workflow", "cog"]),
    ("technik", &["cog", "settings", "wrench"]),
    ("einstellung", &["settings", "cog", "sliders"]),
    ("werkzeug", &["wrench", "hammer", "tool"]),
    ("wartung", &["wrench", "tool"]),
    ("reparatur", &["wrench", "hammer"]),
    ("hammer", &["hammer"]),
    ("bau", &["hammer", "construction", "hard-hat", "building"]),
    ("baustelle", &["construction", "hard-hat"]),
    ("sicherheit", &["shield", "lock", "security"]),
    ("schloss", &["lock"]),
    ("schlussel", &["key"]),
    ("passwort", &["key", "lock", "password"]),
    ("schutz", &["shield"]),
    ("forschung", &["flask", "microscope", "science"]),
    ("wissenschaft", &["flask", "atom", "microscope"]),
    ("labor", &["flask", "beaker", "lab"]),
    ("experiment", &["beaker", "flask", "test"]),
    ("test", &["flask", "test", "check"]),
    ("qualitat", &["badge-check", "award", "check"]),
    ("messung", &["ruler", "gauge", "measure"]),
    ("messen", &["ruler", "gauge"]),
    ("design", &["palette", "pen-tool", "brush"]),
    ("farbe", &["palette", "paint"]),
    ("kunst", &["palette", "brush", "art"]),
    ("bild", &["image", "picture", "photo"]),
    ("foto", &["camera", "image"]),
    ("kamera", &["camera"]),
    ("video", &["video", "film"]),
    ("film", &["film", "clapperboard"]),
    ("musik", &["music", "headphones"]),
    ("audio", &["audio", "mic", "headphones"]),
    ("mikrofon", &["mic"]),
    ("spiel", &["gamepad", "dice", "game"]),
    ("freizeit", &["gamepad", "tent", "palmtree"]),
    ("urlaub", &["palmtree", "plane", "luggage", "vacation"]),
    ("reise", &["plane", "luggage", "travel", "map"]),
    ("flug", &["plane"]),
    ("flugzeug", &["plane"]),
    ("auto", &["car"]),
    ("fahrzeug", &["car", "truck", "vehicle"]),
    ("fahrrad", &["bike", "bicycle"]),
    ("bus", &["bus"]),
    ("zug", &["train"]),
    ("bahn", &["train", "tram"]),
    ("schiff", &["ship"]),
    ("boot", &["sailboat", "ship"]),
    ("lkw", &["truck"]),
    ("verkehr", &["car", "traffic"]),
    ("karte", &["map", "card"]),
    ("ort", &["map-pin", "location"]),
    ("standort", &["map-pin", "location"]),
    ("welt", &["globe", "earth", "world"]),
    ("erde", &["earth", "globe"]),
    ("natur", &["leaf", "tree", "mountain", "nature"]),
    ("pflanze", &["leaf", "sprout", "plant", "flower"]),
    ("blume", &["flower"]),
    ("baum", &["tree"]),
    ("garten", &["shovel", "flower", "sprout", "garden"]),
    ("tier", &["dog", "cat", "rabbit", "paw", "animal"]),
    ("hund", &["dog"]),
    ("katze", &["cat"]),
    ("vogel", &["bird"]),
    ("fisch", &["fish"]),
    ("wetter", &["cloud", "sun", "weather"]),
    ("sonne", &["sun"]),
    ("regen", &["cloud-rain", "umbrella"]),
    ("schnee", &["snowflake"]),
    ("wolke", &["cloud"]),
    ("cloud", &["cloud"]),
    ("feuer", &["flame", "fire"]),
    ("wasser", &["droplet", "waves", "water"]),
    ("berg", &["mountain"]),
    ("meer", &["waves", "anchor"]),
    ("mond", &["moon"]),
    ("nacht", &["moon"]),
    ("licht", &["lightbulb", "sun", "lamp"]),
    ("lampe", &["lamp"]),
    ("herz", &["heart"]),
    ("liebe", &["heart"]),
    ("freund", &["users", "heart", "handshake"]),
    ("geschenk", &["gift"]),
    ("feier", &["party-popper", "cake", "celebration"]),
    ("party", &["party-popper"]),
    ("geburtstag", &["cake", "gift"]),
    ("kuchen", &["cake"]),
    ("erfolg", &["trophy", "award", "medal"]),
    ("preisverleihung", &["trophy"]),
    ("pokal", &["trophy"]),
    ("auszeichnung", &["award", "medal"]),
    ("schnell", &["zap", "rocket", "fast"]),
    ("blitz", &["zap"]),
    ("start", &["rocket", "play"]),
    ("wachstum", &["trending-up", "sprout", "chart"]),
    ("statistik", &["chart", "bar-chart"]),
    ("diagramm", &["chart"]),
    ("bericht", &["file-text", "chart", "report"]),
    ("analyse", &["chart", "search", "analytics"]),
    ("suche", &["search"]),
    ("lupe", &["search"]),
    ("frage", &["help", "circle-help", "question"]),
    ("hilfe", &["help", "life-buoy", "lifebuoy"]),
    ("info", &["info"]),
    ("ziele", &["target"]),
    ("plan", &["map", "calendar", "clipboard-list"]),
    ("strategie", &["chess", "target", "map"]),
    ("verhandlung", &["handshake"]),
    ("vertrieb", &["handshake", "trending-up", "sales"]),
    ("einkaufswagen", &["shopping-cart"]),
    ("personal", &["users", "id-card"]),
    ("bewerbung", &["file-user", "user", "id-card"]),
    ("ausweis", &["id-card"]),
    ("sprache", &["languages", "message"]),
    ("ubersetzung", &["languages"]),
    ("stadt", &["building", "city", "landmark"]),
    ("gebaude", &["building"]),
    ("schloss_", &["castle"]),
    ("kirche", &["church"]),
    ("kreuz", &["cross"]),
    ("zelt", &["tent"]),
    ("camping", &["tent"]),
    ("kleidung", &["shirt"]),
    ("mode", &["shirt"]),
    ("schuh", &["footprints"]),
    ("brille", &["glasses"]),
    ("auge", &["eye"]),
    ("ohr", &["ear"]),
    ("hand", &["hand"]),
    ("daumen", &["thumbs-up"]),
    ("stern_", &["star"]),
    ("krone", &["crown"]),
    ("diamant", &["gem", "diamond"]),
    ("schmuck", &["gem"]),
    ("muell", &["trash"]),
    ("müll", &["trash"]),
    ("papierkorb", &["trash"]),
    ("loschen", &["trash", "delete"]),
    ("verbindung", &["link", "plug", "connection"]),
    ("link", &["link"]),
    ("teilen", &["share"]),
    ("upload", &["upload"]),
    ("download", &["download"]),
    ("speichern", &["save", "hard-drive"]),
    ("drucker", &["printer"]),
    ("drucken", &["printer"]),
    ("scanner", &["scan"]),
    ("pfeil", &["arrow"]),
    ("richtung", &["compass", "arrow", "navigation"]),
    ("kompass", &["compass"]),
    ("anker", &["anchor"]),
    ("schiene", &["train"]),
    ("tankstelle", &["fuel"]),
    ("tanken", &["fuel"]),
    ("parken", &["parking", "circle-parking"]),
    ("strasse", &["road", "route"]),
    ("route", &["route"]),
    ("wurfel", &["dice", "box"]),
    ("puzzle", &["puzzle"]),
    ("baustein", &["blocks", "puzzle", "box"]),
    ("modul", &["blocks", "package", "box"]),
    ("schicht", &["layers"]),
    ("ebene", &["layers"]),
    ("kreis", &["circle"]),
    ("quadrat", &["square"]),
    ("dreieck", &["triangle"]),
    ("form", &["shapes"]),
    ("formen", &["shapes"]),
    ("raster", &["grid"]),
    ("tabelle", &["table", "sheet"]),
    ("kanban", &["kanban"]),
];

fn fold(s: &str) -> String {
    s.to_lowercase().replace('ä', "a").replace('ö', "o").replace('ü', "u").replace('ß', "ss")
}

struct Catalog {
    names: Vec<String>,
    tags: HashMap<String, Vec<String>>,
    de: Vec<(String, Vec<String>)>,
}

fn catalog() -> &'static Catalog {
    static C: OnceLock<Catalog> = OnceLock::new();
    C.get_or_init(|| {
        let raw: HashMap<String, Vec<String>> = serde_json::from_str(TAGS_JSON).unwrap_or_default();
        let mut names: Vec<String> = raw.keys().cloned().collect();
        names.sort();
        let tags = raw.into_iter().map(|(k, v)| (k, v.iter().map(|t| fold(t)).collect())).collect();
        let de = DE.iter().map(|(k, v)| (fold(k.trim_end_matches('_')), v.iter().map(|s| s.to_string()).collect())).collect();
        Catalog { names, tags, de }
    })
}

/// Every icon name (kebab-case, as stored in Topic.icon), alphabetical.
pub fn icon_names() -> &'static [String] {
    &catalog().names
}

fn expand(term: &str) -> Vec<String> {
    let mut out = vec![term.to_string()];
    if term.chars().count() >= 3 {
        for (k, v) in &catalog().de {
            if k.starts_with(term) {
                for e in v {
                    if !out.contains(e) {
                        out.push(e.clone());
                    }
                }
            }
        }
    }
    out
}

fn score_term(name: &str, words: &[&str], tags: &[String], terms: &[String]) -> u32 {
    let mut best = 0;
    for e in terms {
        let e = e.as_str();
        let s = if name == e {
            100
        } else if words.first() == Some(&e) {
            85
        } else if words.contains(&e) {
            80
        } else if name.starts_with(e) {
            60
        } else if name.contains(e) {
            40
        } else {
            let mut b = 0;
            for t in tags {
                if t == e {
                    b = b.max(50);
                } else if t.starts_with(e) || t.contains(&format!(" {e}")) {
                    b = b.max(25);
                } else if e.len() >= 4 && t.contains(e) {
                    b = b.max(10);
                }
            }
            b
        };
        best = best.max(s);
    }
    best
}

/// iconCatalog.ts searchIcons: names matching every word, best first.
pub fn search_icons(query: &str) -> Vec<&'static str> {
    let c = catalog();
    let q = fold(query);
    let terms: Vec<&str> = q.split_whitespace().collect();
    if terms.is_empty() {
        return c.names.iter().map(String::as_str).collect();
    }
    let expanded: Vec<Vec<String>> = terms.iter().map(|t| expand(t)).collect();
    let mut hits: Vec<(&str, u32)> = vec![];
    for name in &c.names {
        let words: Vec<&str> = name.split('-').collect();
        let tags = c.tags.get(name).map(Vec::as_slice).unwrap_or(&[]);
        let mut total = 0;
        for ex in &expanded {
            let s = score_term(name, &words, tags, ex);
            if s == 0 {
                total = 0;
                break;
            }
            total += s;
        }
        if total > 0 {
            hits.push((name.as_str(), total));
        }
    }
    hits.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.len().cmp(&b.0.len())).then(a.0.cmp(b.0)));
    hits.into_iter().map(|(n, _)| n).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn german_words_find_icons() {
        assert!(super::icon_names().len() > 1000);
        let r = super::search_icons("fahrrad");
        assert!(r.iter().take(5).any(|n| n.starts_with("bike") || n.contains("bicycle")), "{:?}", &r[..r.len().min(8)]);
        assert_eq!(super::search_icons("folder")[0], "folder");
        assert!(super::search_icons("geld").iter().take(10).any(|n| n.contains("wallet") || n.contains("banknote")));
    }
}
