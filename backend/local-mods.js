// What a mod file on this computer says about itself, for making an instance
// around it: which Minecraft versions it says it runs on, and its icon.
//
// Each loader writes the game version down its own way:
//
//   fabric.mod.json   "depends": { "minecraft": ">=1.20 <1.21" }    (or a list: any of)
//   quilt.mod.json    "quilt_loader": { "depends": [{ "id": "minecraft", "versions": ... }] }
//   mods.toml         [[dependencies.x]] modId="minecraft" versionRange="[1.20.1,1.21)"
//   mcmod.info        "mcversion": "1.12.2"
//
// Fabric's is a list of predicates (>=, <, ~, ^, 1.20.x, *), all of which
// must hold, and a list of those any one of which will do. Forge's is a
// Maven range, a comma-separated union of intervals. Both are only tested
// here against release ids (1.20.1), which is what the version picker offers
// a mod to be limited to; an exact snapshot id still matches itself.

/** "1.20.1" -> [1, 20, 1]; null for anything that is not a release id. */
function parts(v) {
  const m = /^(\d+)\.(\d+)(?:\.(\d+))?$/.exec(String(v || "").trim());
  return m ? [Number(m[1]), Number(m[2]), Number(m[3] || 0)] : null;
}
function cmp(a, b) {
  for (let i = 0; i < 3; i++) if (a[i] !== b[i]) return a[i] < b[i] ? -1 : 1;
  return 0;
}

// One Fabric predicate against one version.
function fabricOne(pred, v, vp) {
  let p = String(pred || "").trim();
  if (!p || p === "*") return true;
  const op = /^(>=|<=|>|<|=|~|\^)?\s*(.*)$/.exec(p);
  const kind = op[1] || "";
  let target = op[2].trim();
  // 1.20.x / 1.20.* : that minor line.
  const wild = /^(\d+)\.(\d+)\.[x*X]$/.exec(target) || /^(\d+)\.[x*X]$/.exec(target);
  if (wild && !kind) {
    if (!vp) return false;
    return wild.length === 3 ? vp[0] === +wild[1] && vp[1] === +wild[2] : vp[0] === +wild[1];
  }
  // A pre-release suffix (1.20-alpha.1) is read as the release it leads to.
  target = target.replace(/-.*$/, "");
  const tp = parts(target);
  if (!tp) return !kind && target === String(v);
  if (!vp) return false;
  const c = cmp(vp, tp);
  switch (kind) {
    case ">=": return c >= 0;
    case "<=": return c <= 0;
    case ">": return c > 0;
    case "<": return c < 0;
    case "~": return c >= 0 && vp[0] === tp[0] && vp[1] === tp[1];
    case "^": return c >= 0 && vp[0] === tp[0];
    default: {
      // "1.20" names 1.20 itself; written with fewer parts it still only
      // matches exactly that release.
      return c === 0;
    }
  }
}
// A Fabric version spec: a string of space-separated predicates (all), or a
// list of those (any).
function fabricAccepts(spec, v) {
  const vp = parts(v);
  const one = (s) => String(s).trim().split(/\s+/).filter(Boolean).every(p => fabricOne(p, v, vp));
  if (Array.isArray(spec)) return spec.length ? spec.some(s => one(s)) : true;
  if (spec == null || spec === "") return true;
  return one(spec);
}

// A Maven range: "[1.20,1.21)", "[1.20.1]", "1.20.1" (soft: at least), or a
// union "[1.18,1.19),[1.20,)".
function mavenAccepts(range, v) {
  const r = String(range || "").trim();
  if (!r || r === "*") return true;
  const vp = parts(v);
  if (!/^[\[(]/.test(r)) {
    const tp = parts(r);
    return tp && vp ? cmp(vp, tp) >= 0 : r === String(v);
  }
  if (!vp) return false;
  const re = /([\[(])\s*([^,\])]*?)\s*(?:,\s*([^\])]*?)\s*)?([\])])/g;
  let m, any = false;
  while ((m = re.exec(r))) {
    any = true;
    const [, open, lo, hi, close] = m;
    const single = m[0].indexOf(",") < 0;
    const lp = lo ? parts(lo.replace(/-.*$/, "")) : null;
    if (single) { if (lp && cmp(vp, lp) === 0) return true; continue; }
    const hp = hi ? parts(hi.replace(/-.*$/, "")) : null;
    if (lo && !lp) continue;
    if (hi && !hp) continue;
    const okLo = !lp || (open === "[" ? cmp(vp, lp) >= 0 : cmp(vp, lp) > 0);
    const okHi = !hp || (close === "]" ? cmp(vp, hp) <= 0 : cmp(vp, hp) < 0);
    if (okLo && okHi) return true;
  }
  return !any;
}

/** Does what the mod declared take this Minecraft version? */
export function mcAccepts(mc, version) {
  if (!mc) return true;
  if (mc.format === "fabric") return fabricAccepts(mc.spec, version);
  if (mc.format === "maven") return mavenAccepts(mc.spec, version);
  if (mc.format === "exact") return [].concat(mc.spec).map(String).includes(String(version));
  return true;
}

// The [[dependencies.<id>]] block for minecraft in a mods.toml, read with
// regexes rather than a TOML parser: the file is often hand-written, and only
// the one value is wanted.
function tomlMinecraftRange(text) {
  const blocks = String(text || "").split(/^\s*\[\[/m);
  for (const b of blocks) {
    if (!/^\s*dependencies\./.test(b)) continue;
    if (!/modId\s*=\s*["']minecraft["']/.test(b)) continue;
    const m = /versionRange\s*=\s*["']([^"']*)["']/.exec(b);
    if (m) return m[1];
  }
  return null;
}
const tomlString = (text, key) => {
  const m = new RegExp(`^\\s*${key}\\s*=\\s*["']([^"']+)["']`, "m").exec(String(text || ""));
  return m ? m[1] : null;
};

/**
 * A mod jar's (or pack's) declared Minecraft versions and its icon.
 * `zip` is an AdmZip. Returns { name, mc: {format, spec} | null, icon: dataUrl | null }.
 */
export function readModMeta(zip) {
  const get = (n) => { try { const e = zip.getEntry(n); return e ? e.getData() : null; } catch { return null; } };
  const text = (n) => { const b = get(n); return b ? b.toString("utf8") : null; };
  const pngUrl = (p) => {
    if (!p) return null;
    const clean = String(p).replace(/^\.?\//, "");
    const b = get(clean);
    if (!b || b.length > 2 * 1024 * 1024) return null;
    const mime = /\.jpe?g$/i.test(clean) ? "image/jpeg" : "image/png";
    return `data:${mime};base64,${b.toString("base64")}`;
  };
  const biggest = (icon) => {
    if (!icon) return null;
    if (typeof icon === "string") return icon;
    const sizes = Object.keys(icon).map(Number).filter(Number.isFinite).sort((a, b) => b - a);
    return sizes.length ? icon[String(sizes[0])] : null;
  };
  let name = null, mc = null, icon = null;
  try {
    const fmj = text("fabric.mod.json");
    if (fmj) {
      const j = JSON.parse(fmj);
      name = j.name || j.id || null;
      const d = j.depends && j.depends.minecraft;
      if (d !== undefined) mc = { format: "fabric", spec: d };
      icon = pngUrl(biggest(j.icon));
    }
  } catch { /* on to the others */ }
  if (!name) {
    try {
      const qmj = text("quilt.mod.json");
      if (qmj) {
        const j = JSON.parse(qmj);
        const ql = j.quilt_loader || {};
        name = (ql.metadata && ql.metadata.name) || ql.id || null;
        const dep = (ql.depends || []).find(d => d && (d === "minecraft" || d.id === "minecraft"));
        if (dep && typeof dep === "object" && dep.versions !== undefined) {
          const v = dep.versions;
          mc = { format: "fabric", spec: typeof v === "object" && !Array.isArray(v) ? (v.any || v.all || "*") : v };
        }
        icon = pngUrl(biggest(ql.metadata && ql.metadata.icon));
      }
    } catch { /* on */ }
  }
  if (!name) {
    const toml = text("META-INF/neoforge.mods.toml") || text("META-INF/mods.toml");
    if (toml) {
      name = tomlString(toml, "displayName") || tomlString(toml, "modId");
      const r = tomlMinecraftRange(toml);
      if (r) mc = { format: "maven", spec: r };
      icon = pngUrl(tomlString(toml, "logoFile"));
    }
  }
  if (!name) {
    try {
      const mci = text("mcmod.info");
      if (mci) {
        const a = JSON.parse(mci);
        const m = Array.isArray(a) ? a[0] : (a.modList && a.modList[0]);
        if (m) {
          name = m.name || m.modid || null;
          if (m.mcversion) mc = { format: "exact", spec: [String(m.mcversion)] };
          icon = pngUrl(m.logoFile);
        }
      }
    } catch { /* on */ }
  }
  // A pack, or a mod with no icon of its own declared: pack.png is the
  // conventional one.
  if (!icon) icon = pngUrl("pack.png");
  return { name, mc, icon };
}

export default { readModMeta, mcAccepts };
