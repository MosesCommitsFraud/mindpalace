// Renders the app icon from assets/icon.svg with Electron: npm run icon
// Writes build/icon.png (256 px) and build/icon.ico with every Windows size rendered from the SVG
// itself. A single 256 px image scaled down by Windows looks jagged in the taskbar.
const { app, BrowserWindow } = require("electron");
const fs = require("fs");
const path = require("path");
const [svgPath, out] = process.argv.slice(2).filter((a) => !a.startsWith("--"));
const SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256];

app.disableHardwareAcceleration();
app.whenReady().then(async () => {
  const svg = fs.readFileSync(svgPath, "utf8");
  const w = new BrowserWindow({ width: 256, height: 256, show: false, frame: false, transparent: true, webPreferences: { offscreen: true } });
  const pngs = [];
  for (const s of SIZES) {
    const sized = svg.replace('viewBox="0 0 32 32"', `viewBox="0 0 32 32" width="${s}" height="${s}"`);
    await w.loadURL("data:text/html," + encodeURIComponent(`<html><body style="margin:0;background:transparent">${sized}</body></html>`));
    await new Promise((r) => setTimeout(r, 300));
    const img = await w.webContents.capturePage({ x: 0, y: 0, width: s, height: s });
    // capturePage returns device pixels; bring it back to exactly s x s.
    pngs.push({ size: s, png: img.resize({ width: s, height: s, quality: "best" }).toPNG() });
  }
  fs.writeFileSync(out, pngs.find((p) => p.size === 256).png);
  fs.writeFileSync(path.join(path.dirname(out), "icon.ico"), toIco(pngs));
  app.exit(0);
});

/** .ico with one PNG entry per size (Vista+ reads PNG entries). */
function toIco(images) {
  const header = Buffer.alloc(6 + 16 * images.length);
  header.writeUInt16LE(0, 0);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(images.length, 4);
  let offset = header.length;
  images.forEach(({ size, png }, i) => {
    const o = 6 + 16 * i;
    header.writeUInt8(size >= 256 ? 0 : size, o);
    header.writeUInt8(size >= 256 ? 0 : size, o + 1);
    header.writeUInt16LE(1, o + 4);
    header.writeUInt16LE(32, o + 6);
    header.writeUInt32LE(png.length, o + 8);
    header.writeUInt32LE(offset, o + 12);
    offset += png.length;
  });
  return Buffer.concat([header, ...images.map((i) => i.png)]);
}
