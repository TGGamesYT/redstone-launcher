// The mods a Shaders or Schematics tab depends on.
//
// An instance's Shaders tab is only of use with something that loads shader
// packs (Iris, its Forge port Oculus, OptiFine), and its Schematics tab with
// something that places schematics (Litematica, its Forge port Forgematica,
// the old Schematica). Each tab is shown when that mod is installed or the
// folder it reads exists; with the folder but not the mod, the tab says so and
// offers the right one for the instance's loader and version.
import fs from "fs";
import path from "path";

// Recognised from the jar's file name: the names these mods are published
// under start with the mod's own name.
const SHADER_MODS = [
  { id: "iris", name: "Iris", re: /^iris[-_ +]/i },
  { id: "oculus", name: "Oculus", re: /^oculus[-_ +]/i },
  { id: "optifine", name: "OptiFine", re: /^(preview_)?optifine[-_ +]/i },
];
const SCHEMATIC_MODS = [
  { id: "litematica", name: "Litematica", re: /^litematica[-_ +]/i },
  { id: "forgematica", name: "Forgematica", re: /^forgematica[-_ +]/i },
  { id: "schematica", name: "Schematica", re: /^schematica[-_ +]/i },
];

function installedFrom(modsDir, list) {
  let names = [];
  try { names = fs.readdirSync(modsDir); } catch { return null; }
  for (const n of names) {
    if (!/\.jar$/i.test(n)) continue;          // a .disabled one does nothing
    const m = list.find(x => x.re.test(n));
    if (m) return { id: m.id, name: m.name, file: n };
  }
  return null;
}

const isDir = (p) => { try { return fs.statSync(p).isDirectory(); } catch { return false; } };

// What an instance folder has: the two mods (or null) and whether each folder
// is there.
function features(root) {
  const mods = path.join(root, "mods");
  return {
    shaderMod: installedFrom(mods, SHADER_MODS),
    schematicMod: installedFrom(mods, SCHEMATIC_MODS),
    shaderpacks: isDir(path.join(root, "shaderpacks")),
    schematics: isDir(path.join(root, "schematics")),
  };
}

// Which Modrinth projects to try, in order, for a loader. The first with a
// build for the instance's version and loader is the one installed.
function candidates(kind, loader) {
  const l = String(loader || "vanilla").toLowerCase();
  if (kind === "shader") {
    if (l === "fabric" || l === "quilt") return ["iris"];
    if (l === "neoforge") return ["iris", "oculus"];
    if (l === "forge") return ["oculus"];
    return [];
  }
  if (kind === "schematic") {
    if (l === "fabric" || l === "quilt") return ["litematica"];
    if (l === "neoforge") return ["forgematica"];
    if (l === "forge") return ["litematica", "forgematica", "schematica"];
    return [];
  }
  return [];
}

// The loaders a Modrinth build may list and still run here: Quilt runs
// Fabric mods.
function loadersFor(loader) {
  const l = String(loader || "").toLowerCase();
  return l === "quilt" ? ["quilt", "fabric"] : [l];
}

// The schematic files a tab lists, in schematics/ and its folders.
const SCHEMATIC_EXT = /\.(litematic|schematic|schem|nbt)$/i;
function listSchematics(root) {
  const base = path.join(root, "schematics");
  const out = [];
  const walk = (dir, rel, depth) => {
    let ents = [];
    try { ents = fs.readdirSync(dir, { withFileTypes: true }); } catch { return; }
    for (const d of ents) {
      const r = rel ? `${rel}/${d.name}` : d.name;
      if (d.isDirectory()) { if (depth < 6) walk(path.join(dir, d.name), r, depth + 1); continue; }
      if (!SCHEMATIC_EXT.test(d.name)) continue;
      let st = null;
      try { st = fs.statSync(path.join(dir, d.name)); } catch { continue; }
      out.push({ name: d.name, rel: r, folder: rel, size: st.size, mtime: st.mtimeMs, format: d.name.split(".").pop().toLowerCase() });
    }
  };
  walk(base, "", 0);
  return out.sort((a, b) => a.rel.localeCompare(b.rel));
}

// A path a page sent, made safe: inside schematics/ and nowhere else.
function schematicPath(root, rel) {
  const base = path.resolve(root, "schematics");
  const p = path.resolve(base, String(rel || ""));
  if (p === base || !p.startsWith(base + path.sep)) return null;
  return p;
}

// The format the instance's schematic mod reads, for downloading in.
// Litematica (and Forgematica) read .litematic and also load Sponge .schem
// and the old .schematic; Schematica reads only .schematic.
function preferredFormat(mod) {
  if (!mod) return null;
  return mod.id === "schematica" ? "schematic" : "litematic";
}

export { features, candidates, loadersFor, listSchematics, schematicPath, preferredFormat, SCHEMATIC_EXT, SHADER_MODS, SCHEMATIC_MODS };
