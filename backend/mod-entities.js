/**
 * The mobs an instance's MODS add, for the icon picker.
 *
 * The game's own mobs are read out of the client jar by running
 * LayerDefinitions.createRoots (entity-models.js). Nothing there knows about
 * a mod's: a mod registers its layers from its own client initialiser, and
 * those are not in the game's catalogue. So they are found in the mod jars
 * themselves, two ways:
 *
 *   GeckoLib models. Most modded mobs with any animation are GeckoLib, and
 *   GeckoLib keeps the model as data: a Bedrock geometry file,
 *   assets/<ns>/geo/**.geo.json (GeckoLib 4) or
 *   assets/<ns>/geckolib/models/**.geo.json (GeckoLib 5). Those are read for
 *   every version.
 *
 *   Models written in Java, the way the game's are: a static method that
 *   returns a LayerDefinition, usually createBodyLayer. Those are run by the
 *   same interpreter that runs the game's -- which needs the mod's code to
 *   name the game's classes the way the client jar does. From 26.1 the
 *   client ships unobfuscated and mods are compiled against those same
 *   names, so it does. Before that, a Fabric mod names them in intermediary
 *   and a client jar in obfuscated names, and nothing here maps between the
 *   two, so older versions get only the GeckoLib ones.
 *
 * A layer comes back in the same shape entity-models.js's flatten() gives a
 * vanilla one, with where its texture probably is.
 */
import { JPose, JDeform, JPart, JMesh, JLayer, flatten, EntityModels } from './entity-models.js';
import { identityMappings } from './mc-mappings.js';
import * as MA from './model-assets.js';

const GEO = /^assets\/([a-z0-9_.-]+)\/(?:geo|geckolib\/models)\/(.+)\.geo\.json$/;
// Geometry that is not a mob: held items, blocks, armour worn on a player.
const NOT_A_MOB = /(^|\/)(items?|blocks?|armou?r|armor|equipment|gui)\//i;
const LAYER_RETURN = ')Lnet/minecraft/client/model/geom/builders/LayerDefinition;';

const rad = (deg) => (Number(deg) || 0) * Math.PI / 180;
const v3 = (a, d = 0) => (Array.isArray(a) ? [Number(a[0]) || d, Number(a[1]) || d, Number(a[2]) || d] : [d, d, d]);

// ── Bedrock geometry to the game's model tree ───────────────────────────────
//
// Bedrock geometry is +Y up with every pivot and every cube in the model's
// own absolute space. A Java model is +Y DOWN with the origin 24 pixels up
// (a mob's feet are at y = 24), each part posed relative to its parent and
// each box relative to its part.
//
// What matters is how GeckoLib draws the file in game, since that is the mob
// people know. GeckoLib negates x as it loads a geometry (its pivots and its
// cubes) and draws +Y up; the game draws a Java model under scale(-1, -1, 1).
// So the same mob in both is java = (x, 24 - y, z): x is NOT negated, and
// the y flip is the whole difference. The game's own pig agrees -- its
// Bedrock leg0 and its Java right hind leg are both at x = -3.
//
// Rotations carry over as they are written. GeckoLib turns a bone by
// (-x, -y, +z) degrees in its x-negated space; carried through the game's
// flip that is (+x, +y, +z) in Java's. The pig again: its body is rotation
// [90, 0, 0] in Bedrock and offsetAndRotation(0, 11, 2, PI/2, 0, 0) in Java.
//
// The box unwrap needs nothing: GeckoLib lays the same regions on the same
// sides the game's unwrap does (both draw the same mob textures). A per-face
// UV named "east" is drawn on GeckoLib's +x, which is the Java model's -x,
// its west; so east and west swap there.
const toJava = ([x, y, z]) => [x, 24 - y, z];

function geometries(json) {
  const out = [];
  if (json && Array.isArray(json['minecraft:geometry'])) {
    for (const g of json['minecraft:geometry']) {
      const d = g.description || {};
      out.push({ id: d.identifier || '', texW: d.texture_width, texH: d.texture_height, bones: g.bones || [] });
    }
  } else if (json && typeof json === 'object') {
    // The old (1.8) format: "geometry.name": { texturewidth, bones }.
    for (const [k, g] of Object.entries(json)) {
      if (!/^geometry\./.test(k) || !g || typeof g !== 'object') continue;
      out.push({ id: k.split(':')[0], texW: g.texturewidth, texH: g.textureheight, bones: g.bones || [] });
    }
  }
  return out;
}

export function geoToLayer(geo) {
  const texW = Number(geo.texW) || 64, texH = Number(geo.texH) || 64;
  const root = new JPart(null, JPose.ZERO);
  const bones = (geo.bones || []).filter(b => b && b.name);
  const kids = new Map();
  for (const b of bones) {
    const p = b.parent || '';
    if (!kids.has(p)) kids.set(p, []);
    kids.get(p).push(b);
  }
  const names = new Set(bones.map(b => b.name));

  const boxFor = (cube, bone, ref) => {
    const o = v3(cube.origin), s = v3(cube.size);
    const inf = Number(cube.inflate ?? bone.inflate ?? 0) || 0;
    // The box's lowest corner in Java space: y runs the other way.
    const min = [o[0], 24 - (o[1] + s[1]), o[2]];
    const box = {
      x: min[0] - ref[0], y: min[1] - ref[1], z: min[2] - ref[2],
      w: s[0], h: s[1], d: s[2],
      u: 0, v: 0, mirror: !!(cube.mirror ?? bone.mirror),
      grow: inf ? new JDeform(inf, inf, inf) : JDeform.NONE,
      texScaleU: 1, texScaleV: 1,
    };
    if (Array.isArray(cube.uv)) {
      box.u = Number(cube.uv[0]) || 0; box.v = Number(cube.uv[1]) || 0;
    } else if (cube.uv && typeof cube.uv === 'object') {
      // Per-face: each face names its own rectangle. Bedrock's east is drawn
      // on the Java model's west and the other way about (see toJava).
      const SWAP = { east: 'west', west: 'east' };
      const faceUv = {};
      for (const dir of ['north', 'south', 'east', 'west', 'up', 'down']) {
        const f = cube.uv[dir];
        if (!f || !Array.isArray(f.uv)) continue;
        const [u, v] = f.uv.map(Number);
        const [w, h] = Array.isArray(f.uv_size) ? f.uv_size.map(Number)
          : (dir === 'up' || dir === 'down' ? [s[0], s[2]] : (dir === 'east' || dir === 'west' ? [s[2], s[1]] : [s[0], s[1]]));
        faceUv[SWAP[dir] || dir] = [u, v, u + w, v + h];
      }
      box.faceUv = faceUv;
      box.mirror = false;              // per-face UVs say exactly where; nothing to mirror
    }
    return box;
  };

  const build = (bone, parentPart, parentRef) => {
    const pj = toJava(v3(bone.pivot));
    const r = v3(bone.rotation);
    const part = parentPart.addOrReplaceChild(bone.name, new JPart(null,
      new JPose(pj[0] - parentRef[0], pj[1] - parentRef[1], pj[2] - parentRef[2], rad(r[0]), rad(r[1]), rad(r[2]))));
    for (const cube of (bone.cubes || [])) {
      if (!cube || !Array.isArray(cube.size)) continue;
      const cr = v3(cube.rotation);
      if (cr[0] || cr[1] || cr[2]) {
        // A cube turned on its own pivot is a part of its own in Java terms.
        const cp = toJava(cube.pivot ? v3(cube.pivot) : v3(bone.pivot));
        const sub = new JPart(null, new JPose(cp[0] - pj[0], cp[1] - pj[1], cp[2] - pj[2], rad(cr[0]), rad(cr[1]), rad(cr[2])));
        sub.cubes.push(boxFor(cube, bone, cp));
        part.children.set(`${bone.name}~${part.children.size}`, sub);
      } else {
        part.cubes.push(boxFor(cube, bone, pj));
      }
    }
    for (const child of (kids.get(bone.name) || [])) build(child, part, pj);
  };
  // A bone whose parent is missing is drawn from the root rather than lost.
  for (const b of bones) if (!b.parent || !names.has(b.parent)) build(b, root, [0, 0, 0]);
  return flatten(new JLayer(new JMesh(root), texW, texH));
}

// ── Where a layer's texture is ──────────────────────────────────────────────
const MIN_SCORE = 60;
const ENTITY_TEX = /^assets\/[a-z0-9_.-]+\/textures\/(entity|entities|mob|mobs)\//;
const words = (s) => String(s || '').toLowerCase().split(/[^a-z0-9]+/).filter(Boolean);

/**
 * The likeliest textures for a layer called `name` in namespace `ns`, best
 * first, as { path, score } -- 100 for the mob's own name exactly, 70 or so
 * for a file with every word of it and a little more (a variant), 30-odd for
 * a file that only shares a word. A mod's mob texture is nearly always under textures/entity/, named
 * after the mob, sometimes in a folder of the same name.
 */
export function textureCandidates(pngs, ns, name, hintDir = '') {
  const prefix = `assets/${ns}/textures/`;
  const stem = String(name).toLowerCase();
  const squashed = stem.replace(/_/g, '');
  const want = new Set(words(stem));
  const scored = [];
  for (const p of pngs) {
    if (!p.startsWith(prefix)) continue;
    const rel = p.slice(prefix.length);
    const file = rel.slice(rel.lastIndexOf('/') + 1).replace(/\.png$/, '').toLowerCase();
    const dir = rel.includes('/') ? rel.slice(0, rel.lastIndexOf('/')) : '';
    let score = 0;
    if (file === stem) score = 100;
    else if (file.replace(/_/g, '') === squashed) score = 95;
    else if (dir.split('/').pop() === stem && /^(texture|skin|default|normal|base)$/.test(file)) score = 85;
    else {
      const fw = words(file);
      const shared = fw.filter(w => want.has(w)).length;
      if (shared && shared === want.size) score = 70 - (fw.length - shared) * 5;
      else if (shared) score = 30 + shared * 5;
    }
    if (!score) continue;
    if (/(^|\/)entity\//.test(rel) || /^entity/.test(rel)) score += 10;
    if (hintDir && dir === hintDir) score += 8;
    // Glow, emissive and eye layers are drawn over a mob, not on it.
    if (/(_glow\w*|_emissive|_eyes|_overlay|_layer|_highlight)$/.test(file)) score -= 40;
    scored.push({ path: p, score });
  }
  // A file that only shares a word with the mob is somebody else's -- a
  // player model matched a footprint particle on "player" -- so only close
  // matches are offered at all.
  return scored.filter(x => x.score >= MIN_SCORE).sort((a, b) => b.score - a.score);
}

// ── The catalogue ───────────────────────────────────────────────────────────
const snake = (s) => String(s).replace(/([a-z0-9])([A-Z])/g, '$1_$2').replace(/([A-Z])([A-Z][a-z])/g, '$1_$2').toLowerCase();

// What a Java model class is a model OF: FooBarModel -> foo_bar.
function javaLayerName(className, methodName) {
  const simple = className.split('/').pop().replace(/\$.*/, '');
  let base = snake(simple.replace(/(Entity)?Model$/, '') || simple);
  const m = String(methodName).replace(/^(create|get)/, '').replace(/(Body)?(Layer|Model|ModelData|TexturedModelData|Mesh)$/, '');
  if (m && !/^(body|textured|)$/i.test(m)) base += '_' + snake(m);
  return base;
}

// Which namespace a jar's mobs are in: the one with entity textures, else
// the first that is not the game's.
function jarNamespaces(names) {
  const all = new Map();
  for (const n of names) {
    const m = /^assets\/([a-z0-9_.-]+)\/textures\/(entity|entities|mob)\//.exec(n);
    if (m) all.set(m[1], (all.get(m[1]) || 0) + 1);
  }
  const best = [...all].filter(([ns]) => ns !== 'minecraft').sort((a, b) => b[1] - a[1]);
  if (best.length) return best[0][0];
  for (const n of names) {
    const m = /^assets\/([a-z0-9_.-]+)\//.exec(n);
    if (m && m[1] !== 'minecraft') return m[1];
  }
  return null;
}

/**
 * Every mob the given mod jars add.
 *
 *   sources: model-assets sources ({ label, kind, get, list }) for the mods
 *   clientJar: the version's client jar source, for running Java models
 *
 * Returns Map "<ns>:<name>" -> { elements, texWidth, texHeight, blockSpace,
 *   ns, name, from, textures: [path, ...] }.
 */
export async function modEntityLayers({ sources, clientJar, log = () => { } }) {
  const out = new Map();
  const mods = (sources || []).filter(s => s && s.kind === 'mod');
  const pngsOf = (names) => names.filter(n => n.endsWith('.png') && n.startsWith('assets/'));

  // GeckoLib.
  for (const s of mods) {
    let names = [];
    try { names = s.list(); } catch { continue; }
    const pngs = pngsOf(names);
    for (const n of names) {
      const m = GEO.exec(n);
      if (!m || NOT_A_MOB.test(m[2])) continue;
      const ns = m[1];
      const file = m[2].split('/').pop();
      let json;
      try { json = JSON.parse(String(await s.get(n))); } catch { continue; }
      const geos = geometries(json);
      for (const g of geos) {
        const gname = geos.length > 1 ? (g.id.replace(/^geometry\./, '') || file) : file;
        const key = `${ns}:${gname}`;
        if (out.has(key)) continue;
        try {
          const sub = m[2].includes('/') ? m[2].slice(0, m[2].lastIndexOf('/')) : '';
          const textures = textureCandidates(pngs, ns, gname, sub ? `entity/${sub.replace(/^entity\/?/, '')}`.replace(/\/$/, '') : 'entity');
          // A mob, and not a held item, a block or a projectile that keeps
          // its geometry in the same folder (a mod with one flat geo/ folder
          // has its masks and boulders beside its mobs): filed under entity/,
          // or wearing a texture from textures/entity/.
          const isMob = /(^|\/)entit(y|ies)(\/|$)/.test(sub) || (textures[0] && ENTITY_TEX.test(textures[0].path));
          if (!isMob || !textures.length) continue;
          const L = geoToLayer(g);
          if (!L.elements.length) continue;
          out.set(key, { ...L, ns, name: gname, from: s.label, textures });
        } catch (err) { log(`mod entities: ${n}: ${err && err.message}`); }
      }
    }
  }

  // Java models -- only where the game's classes are named the way the mods
  // name them (26.1 and later; see the top of the file).
  const clientNames = (() => { try { return clientJar ? clientJar.list() : []; } catch { return []; } })();
  const named = clientNames.some(n => n.startsWith('net/minecraft/client/model/'));
  if (named) {
    const maps = identityMappings(clientNames);
    for (const s of mods) {
      let names = [];
      try { names = s.list(); } catch { continue; }
      // Model classes, by where mods keep them; reading every class of every
      // mod to look would take minutes on a big pack.
      const classes = names.filter(n => n.endsWith('.class') && /model/i.test(n) && !/mixin/i.test(n));
      if (!classes.length) continue;
      const ns = jarNamespaces(names);
      if (!ns) continue;
      const pngs = pngsOf(names);
      // One interpreter per mod: the mod's own classes in front of the game's.
      const em = new EntityModels({ stack: MA.makeStack([s, clientJar]), maps, log: () => { } });
      for (const c of classes) {
        let buf;
        try { buf = await s.get(c); } catch { continue; }
        if (!buf || !buf.includes('LayerDefinition')) continue;
        const cls = await em.loadClass(c.slice(0, -'.class'.length));
        if (!cls) continue;
        const real = c.slice(0, -'.class'.length).replace(/\//g, '.');
        const methods = [...new Set(cls.methods
          .filter(m => m.static && m.code && String(m.descriptor).endsWith(LAYER_RETURN))
          .map(m => m.name))];
        for (const mname of methods) {
          const lname = javaLayerName(c.slice(0, -'.class'.length), mname);
          const key = `${ns}:${lname}`;
          if (out.has(key)) continue;
          try {
            const L = await em.layer(real, mname);
            if (!L || !L.elements.length) continue;
            const textures = textureCandidates(pngs, ns, lname, 'entity');
            if (!textures.length) continue;          // nothing to draw it in
            out.set(key, { ...L, ns, name: lname, from: s.label, textures });
          } catch (err) { log(`mod entities: ${real}.${mname}: ${err && err.message}`); }
        }
      }
    }
  }
  return out;
}

export const _test = { geometries, javaLayerName, jarNamespaces, toJava };
export { ENTITY_TEX };
export default { modEntityLayers, geoToLayer, textureCandidates };
