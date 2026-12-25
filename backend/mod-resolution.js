// What a mod loader said was wrong with the mods it was given, read out of the
// game's log so the launcher can offer to fix it.
//
// Fabric (and Quilt, which kept its wording) prints, after "Mod resolution
// failed" / "Incompatible mods found!", a list headed "More details:" with
// one line per problem, in its own words (fabric-loader's Localization):
//
//   - Mod 'Sodium' (sodium) 0.9.4+mc26.4 requires any 26.4.x version of 'Minecraft' (minecraft), but only the wrong version is present: 26.3!
//   - Mod 'X' (x) 1.0 requires any version of 'Fabric API' (fabric-api), which is missing!
//   - Mod 'X' (x) 1.0 requires version 2.0 or later of 'Y' (y), but only the wrong version is present: 1.5!
//   - Mod 'X' (x) 1.0 is incompatible with any version of 'Y' (y), but a matching version is present: 2.0!
//
// NeoForge and Forge list "Missing or unsupported mandatory dependencies:"
// with one line per dependency:
//
//   Mod ID: 'minecraft', Requested by: 'sodium', Expected range: '[1.21.4]', Actual version: '1.21.1'
//   Mod ID: 'architectury', Requested by: 'rei', Expected range: '[13,)', Actual version: '[MISSING]'
//
// Each comes back as { kind, modId, modName, modVersion, depId, depName,
// need, present }, where kind is
//   wrong-game   the mod is for another Minecraft version
//   missing      something it needs is not there
//   wrong-dep    something it needs is there in the wrong version
//   conflict     it will not run beside something that is there
// The same problem said twice (Fabric repeats itself) is one problem.

const GAME_IDS = new Set(["minecraft", "java", "fabricloader", "fabric-loader", "quilt_loader", "neoforge", "forge"]);

/** The loader's own words, if the log has a resolution failure in it. */
export function failed(text) {
  return /Mod resolution failed|Incompatible mods? found|Some of your mods are incompatible|Missing or unsupported mandatory dependencies|ModResolutionException/i.test(String(text || ""));
}

export function parse(lines) {
  const text = Array.isArray(lines) ? lines.join("\n") : String(lines || "");
  if (!failed(text)) return [];
  const out = [];
  const seen = new Set();
  const add = (x) => {
    const key = [x.kind, x.modId, x.depId].join("|");
    if (seen.has(key)) return;
    seen.add(key);
    out.push(x);
  };

  // Fabric / Quilt.
  //
  // The dependency is named two ways. One that is installed has a name to
  // give: "of 'Fabric API' (fabric-api)". One that is not installed at all
  // has only the id it was asked for by: "of fabric-api, which is missing!"
  // -- which is exactly the commonest case, a mod's library not added, and
  // the only form the parser used to read was the first.
  const head = String.raw`Mod '([^']+)' \(([^)]+)\) (\S+)`;
  const dep = String.raw`(?:'([^']+)' \(([^)]+)\)|([A-Za-z0-9_.\-]+))`;
  const reNeeds = new RegExp(`${head} requires (.+?) of ${dep}, (which is missing|but only the wrong version is present: ([^!\\n]+))!`, "g");
  const reBreaks = new RegExp(`${head} is incompatible with (.+?) of ${dep}, but a matching version is present: ([^!\\n]+)!`, "g");
  let m;
  while ((m = reNeeds.exec(text))) {
    const [, modName, modId, modVersion, need, depNamed, depIdNamed, depBare, how, present] = m;
    const depId = depIdNamed || depBare, depName = depNamed || depBare;
    const missing = /missing/.test(how);
    const kind = missing ? "missing" : (GAME_IDS.has(depId) && depId === "minecraft" ? "wrong-game" : "wrong-dep");
    add({ kind, modId, modName, modVersion, depId, depName, need: need.trim(), present: missing ? null : String(present).trim() });
  }
  while ((m = reBreaks.exec(text))) {
    const [, modName, modId, modVersion, need, depNamed, depIdNamed, depBare, present] = m;
    const depId = depIdNamed || depBare, depName = depNamed || depBare;
    add({ kind: "conflict", modId, modName, modVersion, depId, depName, need: need.trim(), present: String(present).trim() });
  }

  // NeoForge / Forge.
  const reForge = /Mod ID: '([^']+)', Requested by: '([^']+)', Expected range: '([^']*)', Actual version: '([^']*)'/g;
  while ((m = reForge.exec(text))) {
    const [, depId, modId, need, present] = m;
    const missing = /MISSING/i.test(present);
    const kind = missing ? "missing" : (depId === "minecraft" ? "wrong-game" : "wrong-dep");
    add({ kind, modId, modName: modId, modVersion: null, depId, depName: depId, need, present: missing ? null : present });
  }
  return out;
}

export default { parse, failed };
