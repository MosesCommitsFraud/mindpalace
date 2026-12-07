import assert from "node:assert/strict";
import { test } from "node:test";
import { loadModule } from "./_load.mjs";

const p = await loadModule("electron/importParse.ts");
const enc = (s) => new TextEncoder().encode(s);
const latin1Bytes = (s) => Uint8Array.from([...s].map((c) => c.charCodeAt(0) & 0xff));

test("quoted-printable and base64 decoding", () => {
  const qp = p.decodeQuotedPrintable("Gr=C3=BC=C3=9Fe aus K=C3=B6ln=\r\n, bis Freitag =3D sp=C3=A4testens");
  assert.equal(new TextDecoder().decode(qp), "Grüße aus Köln, bis Freitag = spätestens");
  assert.equal(new TextDecoder().decode(p.decodeQuotedPrintable("Hallo_Welt", true)), "Hallo Welt");
  assert.equal(new TextDecoder().decode(p.decodeBase64("SGFsbG8gV2VsdCDDpMO2w7w=")), "Hallo Welt äöü");
  assert.equal(new TextDecoder().decode(p.decodeBase64("SGFs\r\nbG8")), "Hallo", "line breaks + missing padding");
  assert.equal(p.decodeMimeWords("=?utf-8?Q?Angebot_f=C3=BCr?= =?UTF-8?B?TcO8bGxlcg==?="), "Angebot fürMüller");
  assert.equal(p.decodeMimeWords("Re: =?iso-8859-1?Q?=C4nderung?= Termin"), "Re: Änderung Termin");
});

test("htmlToText keeps structure and decodes entities", () => {
  const t = p.htmlToText("<html><head><style>p{}</style></head><body><p>Hallo&nbsp;Jana,</p><p>bitte bis <b>Freitag</b>:</p><ul><li>Preise &amp; Mengen</li><li>Lieferzeit</li></ul><br>Gr&uuml;&szlig;e</body></html>");
  assert.equal(t, "Hallo Jana,\n\nbitte bis Freitag:\n\n- Preise & Mengen\n- Lieferzeit\n\nGrüße");
});

test("parseEml: multipart/alternative with quoted-printable plain text", () => {
  const eml = [
    "From: =?utf-8?Q?J=C3=BCrgen_M=C3=BCller?= <juergen@example.com>",
    "To: ich@example.com",
    "Subject: =?utf-8?B?QW5nZWJvdCBmw7xyIFByb2pla3QgWA==?=",
    "Date: Fri, 04 Dec 2026 14:03:00 +0100",
    "MIME-Version: 1.0",
    'Content-Type: multipart/alternative; boundary="b1"',
    "",
    "Preamble",
    "--b1",
    "Content-Type: text/plain; charset=utf-8",
    "Content-Transfer-Encoding: quoted-printable",
    "",
    "Hallo,",
    "",
    "k=C3=B6nnt ihr das Angebot bis Freitag schicken? Die Preise bitte mit Jana kl=",
    "=C3=A4ren.",
    "",
    "--b1",
    "Content-Type: text/html; charset=utf-8",
    "",
    "<p>HTML-Version</p>",
    "--b1--",
    "Epilog",
  ].join("\r\n");
  const m = p.parseEml(enc(eml));
  assert.equal(m.source, "mail");
  assert.equal(m.subject, "Angebot für Projekt X");
  assert.equal(m.from, "Jürgen Müller <juergen@example.com>");
  assert.equal(m.date, "2026-12-04T13:03:00.000Z");
  assert.equal(m.body, "Hallo,\n\nkönnt ihr das Angebot bis Freitag schicken? Die Preise bitte mit Jana klären.");
});

test("parseEml: html-only base64 body in windows-1252, nested multipart/mixed with attachment", () => {
  const html = Buffer.from(latin1Bytes("<div>Bitte Rückmeldung zur Lieferung.</div><div>Grüße</div>")).toString("base64");
  const eml = [
    "From: Kunde <k@example.com>",
    "Subject: Lieferung",
    'Content-Type: multipart/mixed; boundary="outer"',
    "",
    "--outer",
    'Content-Type: multipart/alternative; boundary="inner"',
    "",
    "--inner",
    "Content-Type: text/html; charset=windows-1252",
    "Content-Transfer-Encoding: base64",
    "",
    html,
    "--inner--",
    "--outer",
    "Content-Type: text/plain; name=liste.txt",
    "Content-Disposition: attachment; filename=liste.txt",
    "",
    "nicht der Text",
    "--outer--",
  ].join("\n");
  const m = p.parseEml(enc(eml));
  assert.equal(m.subject, "Lieferung");
  assert.equal(m.body, "Bitte Rückmeldung zur Lieferung.\nGrüße");
  assert.equal(m.date, null);
});

/* ---------------- .msg fixture: minimal CFB v3 writer ---------------- */

function u16(n) {
  const b = Buffer.alloc(2);
  b.writeUInt16LE(n);
  return b;
}

/** Builds a compound file with the given root streams; small streams go into the mini stream like real .msg files. */
function buildCfb(streams) {
  const SS = 512;
  const MS = 64;
  const ENDC = 0xfffffffe;
  const FREE = 0xffffffff;
  // mini stream layout
  const miniFat = [];
  const mini = [];
  const placed = streams.map((s) => {
    const start = miniFat.length;
    const n = Math.max(1, Math.ceil(s.data.length / MS));
    for (let i = 0; i < n; i++) miniFat.push(i === n - 1 ? ENDC : start + i + 1);
    const padded = Buffer.alloc(n * MS);
    Buffer.from(s.data).copy(padded);
    mini.push(padded);
    return { ...s, start };
  });
  const miniStream = Buffer.concat(mini);
  const dirCount = streams.length + 1;
  const dirSectors = Math.ceil((dirCount * 128) / SS);
  const miniFatSectors = Math.ceil((miniFat.length * 4) / SS);
  const miniStreamSectors = Math.ceil(miniStream.length / SS);
  // sector layout: [FAT][dir...][miniFAT...][ministream...]
  const fatStart = 0;
  const dirStart = 1;
  const miniFatStart = dirStart + dirSectors;
  const msStart = miniFatStart + miniFatSectors;
  const total = msStart + miniStreamSectors;
  assert.ok(total <= 128, "fixture fits one FAT sector");
  const fat = new Array(128).fill(FREE);
  fat[fatStart] = 0xfffffffd;
  const chainAt = (start, n) => {
    for (let i = 0; i < n; i++) fat[start + i] = i === n - 1 ? ENDC : start + i + 1;
  };
  chainAt(dirStart, dirSectors);
  chainAt(miniFatStart, miniFatSectors);
  chainAt(msStart, miniStreamSectors);

  const header = Buffer.alloc(SS);
  Buffer.from([0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]).copy(header, 0);
  header.writeUInt16LE(0x3e, 0x18);
  header.writeUInt16LE(3, 0x1a);
  header.writeUInt16LE(0xfffe, 0x1c);
  header.writeUInt16LE(9, 0x1e);
  header.writeUInt16LE(6, 0x20);
  header.writeUInt32LE(1, 0x2c); // FAT sectors
  header.writeUInt32LE(dirStart, 0x30);
  header.writeUInt32LE(4096, 0x38);
  header.writeUInt32LE(miniFatStart, 0x3c);
  header.writeUInt32LE(miniFatSectors, 0x40);
  header.writeUInt32LE(ENDC, 0x44);
  header.writeUInt32LE(0, 0x48);
  for (let i = 0; i < 109; i++) header.writeUInt32LE(i === 0 ? fatStart : FREE, 0x4c + i * 4);

  const dirEntry = (name, type, child, right, start, size) => {
    const e = Buffer.alloc(128);
    const nameBuf = Buffer.from(name + "\0", "utf16le");
    nameBuf.copy(e, 0);
    u16(nameBuf.length).copy(e, 64);
    e.writeUInt8(type, 66);
    e.writeUInt8(1, 67);
    e.writeUInt32LE(FREE, 68); // left
    e.writeUInt32LE(right, 72);
    e.writeUInt32LE(child, 76);
    e.writeUInt32LE(start, 116);
    e.writeUInt32LE(size, 120);
    return e;
  };
  const dir = [dirEntry("Root Entry", 5, placed.length ? 1 : FREE, FREE, msStart, miniStream.length)];
  placed.forEach((s, i) => dir.push(dirEntry(s.name, 2, FREE, i + 2 <= placed.length ? i + 2 : FREE, s.start, s.data.length)));
  const dirBuf = Buffer.alloc(dirSectors * SS);
  Buffer.concat(dir).copy(dirBuf);
  // unused directory slots must be empty entries
  const fatBuf = Buffer.alloc(SS);
  fat.forEach((v, i) => fatBuf.writeUInt32LE(v >>> 0, i * 4));
  const miniFatBuf = Buffer.alloc(miniFatSectors * SS, 0xff);
  miniFat.forEach((v, i) => miniFatBuf.writeUInt32LE(v >>> 0, i * 4));
  const msBuf = Buffer.alloc(miniStreamSectors * SS);
  miniStream.copy(msBuf);
  return new Uint8Array(Buffer.concat([header, fatBuf, dirBuf, miniFatBuf, msBuf]));
}

function propsStream(submitMs) {
  const buf = Buffer.alloc(32 + 16);
  const ft = BigInt(submitMs + 11644473600000) * 10000n;
  buf.writeUInt32LE((0x0039 << 16) | 0x0040, 32);
  buf.writeUInt32LE(6, 36);
  buf.writeBigUInt64LE(ft, 40);
  return buf;
}

const utf16 = (s) => Buffer.from(s, "utf16le");

test("parseMsg reads subject, sender, body and submit time from a handcrafted CFB", () => {
  const submit = Date.UTC(2026, 11, 4, 13, 3, 0);
  const longBody = "Hallo zusammen,\r\n\r\nbitte das Angebot für Rothaus bis Freitag prüfen. " + "Details folgen. ".repeat(10);
  const bytes = buildCfb([
    { name: "__substg1.0_0037001F", data: utf16("Angebot Rothaus – Rückfrage") },
    { name: "__substg1.0_0C1A001F", data: utf16("Jürgen Müller") },
    { name: "__substg1.0_0C1F001F", data: utf16("juergen@example.com") },
    { name: "__substg1.0_1000001F", data: utf16(longBody) },
    { name: "__properties_version1.0", data: propsStream(submit) },
  ]);
  const m = p.parseMsg(bytes);
  assert.equal(m.source, "outlook");
  assert.equal(m.subject, "Angebot Rothaus – Rückfrage");
  assert.equal(m.from, "Jürgen Müller <juergen@example.com>");
  assert.equal(m.date, new Date(submit).toISOString());
  assert.ok(m.body.startsWith("Hallo zusammen,\n\nbitte das Angebot für Rothaus bis Freitag prüfen."));
  assert.ok(m.body.length > 150, "multi-mini-sector body read completely");
});

test("parseMsg: ANSI (PT_STRING8) subject and HTML body fallback", () => {
  const bytes = buildCfb([
    { name: "__substg1.0_0037001E", data: latin1Bytes("Änderung Termin\0") },
    { name: "__substg1.0_10130102", data: enc("<p>Neuer Termin: <b>Montag</b> 10 Uhr</p>") },
  ]);
  const m = p.parseMsg(bytes);
  assert.equal(m.subject, "Änderung Termin");
  assert.equal(m.body, "Neuer Termin: Montag 10 Uhr");
  assert.equal(m.date, null);
});

test("parseImportFile: corrupt files fall back to the file name", () => {
  const bad = p.parseImportFile("Mail von Jana.msg", enc("das ist keine msg"));
  assert.equal(bad.ok, false);
  assert.equal(bad.fallback.subject, "Mail von Jana");
  assert.match(bad.error, /msg/i);
  const truncated = buildCfb([{ name: "__substg1.0_0037001F", data: utf16("x") }]).slice(0, 700);
  assert.equal(p.parseImportFile("kaputt.msg", truncated).ok, false);
  const ok = p.parseImportFile("a.eml", enc("Subject: Hi\r\n\r\nText"));
  assert.equal(ok.ok, true);
  assert.equal(ok.message.fileName, "a.eml");
  assert.equal(p.parseImportFile("bild.png", enc("x")).ok, false);
});

test("parseTextImport: Outlook headers, Teams, URL, plain text", () => {
  const outlook = p.parseTextImport(
    "Von: Jana Schmidt <jana@example.com>\nGesendet: Freitag, 4. Dezember 2026 14:03\nAn: Team\nBetreff: Preise Q1\n\nBitte die Preisliste bis Montag aktualisieren.",
  );
  assert.equal(outlook.source, "outlook");
  assert.equal(outlook.from, "Jana Schmidt <jana@example.com>");
  assert.equal(outlook.subject, "Preise Q1");
  assert.equal(new Date(outlook.date).getDate(), 4);
  assert.equal(outlook.body, "Bitte die Preisliste bis Montag aktualisieren.");

  const teams = p.parseTextImport("[10:32] Max Mustermann\nKannst du mir die Folien bis morgen schicken?");
  assert.equal(teams.source, "teams");
  assert.equal(teams.from, "Max Mustermann");
  assert.equal(teams.body, "Kannst du mir die Folien bis morgen schicken?");

  const teamsHtml = p.parseTextImport("Bitte Review machen", '<div itemprop="copy-paste-block">Bitte Review machen</div>');
  assert.equal(teamsHtml.source, "teams");

  assert.equal(p.parseTextImport("https://example.com/ticket/42").source, "web");
  const plain = p.parseTextImport("  Einfach eine Notiz\n\n\n\nmit Absatz ");
  assert.equal(plain.source, "text");
  assert.equal(plain.body, "Einfach eine Notiz\n\nmit Absatz");
  assert.equal(p.parseTextImport("   "), null);
  assert.equal(p.parseTextImport("", "<p>Nur&nbsp;HTML</p>").body, "Nur HTML");
});
