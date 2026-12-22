// Making an instance around mod files from this computer: what versions they
// take, their icons, and a file swapped for its online build when it does not
// take the version picked.
import fs from "fs";
import AdmZip from "adm-zip";
import { mcAccepts, readModMeta } from "../backend/local-mods.js";
let fail = 0;
const ok = (c, m) => { console.log((c ? "ok   " : "FAIL ") + m); if (!c) fail++; };

const F = (spec) => ({ format: "fabric", spec });
const M = (spec) => ({ format: "maven", spec });
ok(mcAccepts(F(">=1.20 <1.21"), "1.20.4") && !mcAccepts(F(">=1.20 <1.21"), "1.21"), "fabric: a range");
ok(mcAccepts(F("~1.20.1"), "1.20.6") && !mcAccepts(F("~1.20.1"), "1.21.1") && !mcAccepts(F("~1.20.1"), "1.20"), "fabric: ~ keeps the minor line");
ok(mcAccepts(F("1.20.x"), "1.20.2") && !mcAccepts(F("1.20.x"), "1.19.4"), "fabric: 1.20.x");
ok(mcAccepts(F(["1.19.4", "1.20.1"]), "1.20.1") && !mcAccepts(F(["1.19.4", "1.20.1"]), "1.20"), "fabric: a list is any of them");
ok(mcAccepts(F("*"), "1.8.9") && mcAccepts(F("1.21-alpha.24.10.a"), "1.21"), "fabric: * and a pre-release");
ok(mcAccepts(M("[1.20.1,1.21)"), "1.20.4") && !mcAccepts(M("[1.20.1,1.21)"), "1.21") && !mcAccepts(M("[1.20.1,1.21)"), "1.20"), "maven: half-open");
ok(mcAccepts(M("[1.20.1]"), "1.20.1") && !mcAccepts(M("[1.20.1]"), "1.20.2"), "maven: exactly one");
ok(mcAccepts(M("[1.21,)"), "1.21.4") && mcAccepts(M("[1.18,1.19),[1.20,)"), "1.18.2") && !mcAccepts(M("[1.18,1.19),[1.20,)"), "1.19.2"), "maven: open end and a union");

const png = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==", "base64");
const fab = new AdmZip();
fab.addFile("fabric.mod.json", Buffer.from(JSON.stringify({ id: "x", name: "X Mod", icon: { "16": "s.png", "128": "assets/x/icon.png" }, depends: { minecraft: "~1.20" } })));
fab.addFile("assets/x/icon.png", png);
const fm = readModMeta(new AdmZip(fab.toBuffer()));
ok(fm.name === "X Mod" && fm.mc.format === "fabric" && fm.mc.spec === "~1.20", "fabric.mod.json: name and range");
ok(fm.icon && fm.icon.startsWith("data:image/png;base64,"), "fabric.mod.json: the biggest icon, read out of the jar");
const forge = new AdmZip();
forge.addFile("META-INF/mods.toml", Buffer.from(`modLoader="javafml"\n[[mods]]\nmodId="y"\ndisplayName="Y Mod"\nlogoFile="logo.png"\n[[dependencies.y]]\nmodId="forge"\nversionRange="[47,)"\n[[dependencies.y]]\nmodId="minecraft"\nmandatory=true\nversionRange="[1.20.1,1.20.2)"\n`));
forge.addFile("logo.png", png);
const fo = readModMeta(new AdmZip(forge.toBuffer()));
ok(fo.name === "Y Mod" && fo.mc.spec === "[1.20.1,1.20.2)" && !!fo.icon, "mods.toml: the minecraft dependency, not forge's, and logoFile");

// The creator's side, cut out of newinstance.js.
const src = fs.readFileSync(new URL("../frontend/newinstance.js", import.meta.url), "utf8");
const cut = (name) => { const i = src.indexOf(`\n  function ${name}(`); return src.slice(i, src.indexOf("\n  }\n", i) + 4); };
const { localLimits, swapForVersion } = new Function(cut("localLimits") + cut("swapForVersion") + "return { localLimits, swapForVersion };")();
const a = { type: "mod", local: true, file: "/a.jar", title: "A", loaders: ["fabric", "quilt"], ownVersions: ["1.20.1"],
  remote: { source: "modrinth", id: "AAA", versions: ["1.20.1", "1.21", "1.21.1"], loaders: ["fabric", "neoforge"] } };
const b = { type: "mod", local: true, file: "/b.jar", title: "B", loaders: ["fabric"], ownVersions: ["1.20.1", "1.21"], remote: null };
const lim = localLimits([a, b, { type: "resourcepack", local: true, file: "/p.zip" }]);
ok(JSON.stringify(lim.supportedVersions) === JSON.stringify(["1.20.1", "1.21"]), "versions: what every mod takes, its own file or its project's builds");
ok(JSON.stringify(lim.supportedLoaders) === JSON.stringify(["fabric"]), "loaders: the same");
ok(Object.keys(localLimits([{ type: "mod", local: true, file: "/c.jar", ownVersions: null, remote: null }])).length === 0, "a mod that says nothing limits nothing");
const sw = swapForVersion([a, b], "1.21");
ok(sw[0].source === "modrinth" && sw[0].id === "AAA" && !sw[0].local && sw[0].instead === "/a.jar", "a file that does not take 1.21 is swapped for its Modrinth build");
ok(sw[1] === b, "a file that takes it is copied in as it is");
ok(swapForVersion([a], "1.20.1")[0] === a, "and the swapped one stays the file when its own version is picked");

console.log(fail ? `\n${fail} failed` : "\nall pass");
process.exit(fail ? 1 : 0);
