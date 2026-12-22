// The loader's account of mods that cannot run, read into problems the
// launcher can offer to fix.
import { parse, failed } from "../backend/mod-resolution.js";
let bad = 0;
const check = (what, got, want) => {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (!ok) bad++;
  console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`));
};
// As reported: a project instance moved to 26.3 with Sodium for 26.4 in it.
const fabric = `[17:55:33] [main/INFO] (FabricLoader/GameProvider) Loading Minecraft 26.3 with Fabric Loader 0.20.1
[17:55:33] [main/WARN] (FabricLoader/Resolution) Mod resolution failed
[17:55:33] [main/INFO] (FabricLoader/Resolution) Immediate reason: [HARD_DEP_INCOMPATIBLE_PRESELECTED sodium 0.9.4+mc26.4 {depends minecraft @ [26.4.x]}, ROOT_FORCELOAD_SINGLE sodium 0.9.4+mc26.4]
[17:55:33] [main/ERROR] (FabricLoader) Incompatible mods found!

net.fabricmc.loader.impl.FormattedException: Some of your mods are incompatible with the game or each other!
A potential solution has been determined, this may resolve your problem:
	 - Replace mod 'Sodium' (sodium) 0.9.4+mc26.4 with any version that is compatible with:
		 - minecraft 26.3
More details:
	 - Mod 'Sodium' (sodium) 0.9.4+mc26.4 requires any 26.4.x version of 'Minecraft' (minecraft), but only the wrong version is present: 26.3!
	at net.fabricmc.loader.impl.FormattedException.ofLocalized(FormattedException.java:51)`.split("\n");
check("the reported log is a resolution failure", failed(fabric.join("\n")), true);
check("and it is one problem: Sodium is for another Minecraft version", parse(fabric),
  [{ kind: "wrong-game", modId: "sodium", modName: "Sodium", modVersion: "0.9.4+mc26.4", depId: "minecraft", depName: "Minecraft", need: "any 26.4.x version", present: "26.3" }]);
const more = `Mod resolution failed
More details:
	 - Mod 'Iris' (iris) 1.8.0 requires any version of 'Fabric API' (fabric-api), which is missing!
	 - Mod 'Iris' (iris) 1.8.0 requires version 0.6.0 or later of 'Sodium' (sodium), but only the wrong version is present: 0.5.8!
	 - Mod 'Iris' (iris) 1.8.0 is incompatible with any version of 'OptiFabric' (optifabric), but a matching version is present: 1.14.3!
	 - Mod 'Iris' (iris) 1.8.0 requires any version of 'Fabric API' (fabric-api), which is missing!`;
check("missing, wrong version of a dependency, and a conflict; said twice is said once", parse(more).map(x => [x.kind, x.modId, x.depId, x.present]),
  [["missing", "iris", "fabric-api", null], ["wrong-dep", "iris", "sodium", "0.5.8"], ["conflict", "iris", "optifabric", "1.14.3"]]);
const neo = `Missing or unsupported mandatory dependencies:
	Mod ID: 'minecraft', Requested by: 'sodium', Expected range: '[1.21.4]', Actual version: '1.21.1'
	Mod ID: 'architectury', Requested by: 'rei', Expected range: '[13,)', Actual version: '[MISSING]'`;
check("NeoForge's wording too", parse(neo).map(x => [x.kind, x.modId, x.depId, x.need, x.present]),
  [["wrong-game", "sodium", "minecraft", "[1.21.4]", "1.21.1"], ["missing", "rei", "architectury", "[13,)", null]]);
check("an ordinary crash is not one", parse("Exception in thread main java.lang.NullPointerException"), []);
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
