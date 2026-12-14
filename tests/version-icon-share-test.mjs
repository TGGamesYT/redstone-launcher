// Version icons: one drawing per icon, and warming them up at start without
// downloading every version's game (backend/icon-models.js versionIcon,
// frontend/icon-warmup.js). Reads Mojang's and the repository's real files,
// so it needs the network.
//
// Each version used to be drawn separately from its own game files, though
// most share an icon with the listed version before them; opening the version
// picker the first time asked for dozens at once and crawled. Now a version
// is drawn from the listed version its icon comes from and kept under that
// name, and warm mode reads the few files it needs rather than downloading
// the whole 25-40 MB jar.
import fs from "fs";
import os from "os";
import path from "path";
import * as IM from "../backend/icon-models.js";

let bad = 0;
const check = (what, got, want) => {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (!ok) bad++;
  console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`));
};
const dir = fs.mkdtempSync(path.join(os.tmpdir(), "version-icons-"));
IM.configure({ dataDir: dir, log: () => { }, findClientJar: () => null, downloadedVersions: () => [] });

const a = await IM.versionIcon({ version: "1.21.10", warm: true });
const b = await IM.versionIcon({ version: "1.21.9", warm: true });
check("1.21.10 shows 1.21.9's block, drawn from 1.21.9 and kept under it", [a.kind, a.cacheAs, !!a.draw], ["model", "1.21.9", true]);
check("and 1.21.9 is the same drawing", b.cacheAs, "1.21.9");

// Once drawn and kept (the renderer stores it), every version sharing it gets
// the file, and none is drawn again.
const png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
await IM.storeVersionIcon({ version: a.cacheAs, dataUrl: png });
const c = await IM.versionIcon({ version: "1.21.10" });
check("after that 1.21.10 is a file, with nothing to draw", [!!c.fileUrl, !!c.draw, /1\.21\.9\.g\d+\.png$/.test(c.fileUrl || "")], [true, false, true]);

await new Promise(r => setTimeout(r, 2000));
const walk = (d) => fs.readdirSync(d, { withFileTypes: true }).flatMap(e => e.isDirectory() ? walk(path.join(d, e.name)) : [path.join(d, e.name)]);
check("warming up downloaded no game jar", walk(dir).filter(f => /\.jar(\.part)?$/i.test(f)).map(f => path.basename(f)), []);

fs.rmSync(dir, { recursive: true, force: true });
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
