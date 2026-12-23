// The mobs an instance's MODS add, in the icon picker.
//
// The game's own mobs are read out of the client jar; a mod's never were, so
// none showed up. They are found in the mod jars now (backend/mod-entities.js):
// GeckoLib's Bedrock geometry files, and models written in Java the way the
// game's are.
//
// The Bedrock-to-Java conversion is checked against the one mob both formats
// ship, the pig: built from the game's Java definition and from its Bedrock
// geometry, it has to come out as the same boxes in the same places with the
// same texture coordinates.
//
// The Java part needs the real 26.4.1 client that entity-parts-test.mjs
// caches, and javac; it is skipped without them.
import fs from "fs";
import os from "os";
import path from "path";
import { execFileSync } from "child_process";
import AdmZip from "adm-zip";
import { fileURLToPath } from "url";
const ROOT = path.join(path.dirname(fileURLToPath(import.meta.url)), "..");
let bad = 0;
const check = (what, got, want) => {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (!ok) bad++;
  console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`));
};
const EM = await import(path.join(ROOT, "backend", "entity-models.js"));
const ME = await import(path.join(ROOT, "backend", "mod-entities.js"));
const { JPose, JCubes, JPart, JMesh, JLayer, flatten } = EM;
const round = (L) => JSON.parse(JSON.stringify(L.elements, (k, v) => (typeof v === "number" ? Math.round(v * 1e4) / 1e4 + 0 : v)));

// ── the pig, both ways ──
{
  // The game's Java definition (PigModel / QuadrupedModel.createBodyMesh).
  const root = new JPart(null, JPose.ZERO);
  root.addOrReplaceChild("head", new JCubes().texOffs(0, 0).addBox({ x: -4, y: -4, z: -8, w: 8, h: 8, d: 8 }), new JPose(0, 12, -6));
  root.addOrReplaceChild("body", new JCubes().texOffs(28, 8).addBox({ x: -5, y: -10, z: -7, w: 10, h: 16, d: 8 }), new JPose(0, 11, 2, Math.PI / 2, 0, 0));
  root.addOrReplaceChild("right_hind_leg", new JCubes().texOffs(0, 16).addBox({ x: -2, y: 0, z: -2, w: 4, h: 6, d: 4 }), new JPose(-3, 18, 7));
  root.addOrReplaceChild("left_hind_leg", new JCubes().texOffs(0, 16).addBox({ x: -2, y: 0, z: -2, w: 4, h: 6, d: 4 }), new JPose(3, 18, 7));
  const java = flatten(new JLayer(new JMesh(root), 64, 64));
  // The game's Bedrock geometry for the same pig.
  const bedrock = ME.geoToLayer({ texW: 64, texH: 64, bones: [
    { name: "head", pivot: [0, 12, -6], cubes: [{ origin: [-4, 8, -14], size: [8, 8, 8], uv: [0, 0] }] },
    { name: "body", pivot: [0, 13, 2], rotation: [90, 0, 0], cubes: [{ origin: [-5, 7, -5], size: [10, 16, 8], uv: [28, 8] }] },
    // The game's Bedrock pig calls them leg0 and leg1; they are the Java
    // model's right and left hind legs, at the same x.
    { name: "right_hind_leg", pivot: [-3, 6, 7], cubes: [{ origin: [-5, 0, 5], size: [4, 6, 4], uv: [0, 16] }] },
    { name: "left_hind_leg", pivot: [3, 6, 7], cubes: [{ origin: [1, 0, 5], size: [4, 6, 4], uv: [0, 16] }] },
  ] });
  check("the pig from its Bedrock geometry is the pig from its Java model: same boxes, places and texture", round(bedrock), round(java));
}

// ── per-face UVs ──
{
  // The same 8-pixel cube, once unwrapped from a corner and once with each
  // face's rectangle written out the way Blockbench writes a box unwrap.
  const box = ME.geoToLayer({ texW: 64, texH: 64, bones: [{ name: "b", pivot: [0, 0, 0], cubes: [{ origin: [-4, 0, -4], size: [8, 8, 8], uv: [0, 0] }] }] });
  const faces = ME.geoToLayer({ texW: 64, texH: 64, bones: [{ name: "b", pivot: [0, 0, 0], cubes: [{ origin: [-4, 0, -4], size: [8, 8, 8], uv: {
    east: { uv: [0, 8], uv_size: [8, 8] }, north: { uv: [8, 8], uv_size: [8, 8] },
    west: { uv: [16, 8], uv_size: [8, 8] }, south: { uv: [24, 8], uv_size: [8, 8] },
    up: { uv: [8, 0], uv_size: [8, 8] }, down: { uv: [16, 8], uv_size: [8, -8] },
  } }] }] });
  check("a cube's per-face UVs draw it the same as its corner unwrap", round(faces).map(e => e.faces), round(box).map(e => e.faces));
  const some = ME.geoToLayer({ texW: 64, texH: 64, bones: [{ name: "b", pivot: [0, 0, 0], cubes: [{ origin: [0, 0, 0], size: [8, 0, 8], uv: { up: { uv: [0, 0], uv_size: [8, 8] } } }] }] });
  // Only the one face it has. (It is filed under the renderer's `down`: the
  // element's own space is Java's, +Y down -- see flatten's SLOT.)
  check("a face a model leaves out is not drawn", Object.keys(some.elements[0].faces).length, 1);
}

// ── in an instance ──
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "rl-modents-"));
const PNG = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==", "base64");
const mods = path.join(tmp, "inst", "mods");
fs.mkdirSync(mods, { recursive: true });
{
  const z = new AdmZip();
  z.addFile("fabric.mod.json", Buffer.from('{"id":"geomod"}'));
  z.addFile("assets/geomod/geo/entity/rock_crab.geo.json", Buffer.from(JSON.stringify({
    format_version: "1.12.0",
    "minecraft:geometry": [{ description: { identifier: "geometry.rock_crab", texture_width: 32, texture_height: 32 },
      bones: [{ name: "shell", pivot: [0, 0, 0], cubes: [{ origin: [-4, 0, -4], size: [8, 4, 8], uv: [0, 0] }] }] }],
  })));
  // A held item's geometry is not a mob.
  z.addFile("assets/geomod/geo/item/crab_claw.geo.json", Buffer.from(JSON.stringify({
    "minecraft:geometry": [{ description: { identifier: "geometry.crab_claw" }, bones: [{ name: "c", cubes: [{ origin: [0, 0, 0], size: [1, 1, 1], uv: [0, 0] }] }] }],
  })));
  z.addFile("assets/geomod/textures/entity/rock_crab.png", PNG);
  z.addFile("assets/geomod/textures/entity/rock_crab_mossy.png", PNG);
  z.writeZip(path.join(mods, "geomod.jar"));
}

// A Java model, compiled the way a mod is: against the game's own class
// names. javac here may be older than the game's class files, so it is
// compiled against stand-ins with the real descriptors (read off the 26.4.1
// client) and then run against the real client.
const CLIENT = path.join(ROOT, "node_modules", ".cache", "mc", "client-26.4.1.jar");
let javaModel = false;
const hasJavac = (() => { try { execFileSync("javac", ["-version"], { stdio: "ignore" }); return true; } catch { return false; } })();
if (fs.existsSync(CLIENT) && hasJavac) {
  const src = path.join(tmp, "src"), out = path.join(tmp, "classes");
  const put = (rel, text) => { const f = path.join(src, rel); fs.mkdirSync(path.dirname(f), { recursive: true }); fs.writeFileSync(f, text); };
  const G = "net/minecraft/client/model/geom";
  put(`${G}/PartPose.java`, "package net.minecraft.client.model.geom; public class PartPose { public static PartPose offset(float x, float y, float z) { return null; } }");
  put(`${G}/builders/CubeListBuilder.java`, "package net.minecraft.client.model.geom.builders; public class CubeListBuilder { public static CubeListBuilder create() { return null; } public CubeListBuilder texOffs(int u, int v) { return this; } public CubeListBuilder addBox(float a, float b, float c, float d, float e, float f) { return this; } }");
  put(`${G}/builders/MeshDefinition.java`, "package net.minecraft.client.model.geom.builders; public class MeshDefinition { public MeshDefinition() {} public PartDefinition getRoot() { return null; } }");
  put(`${G}/builders/PartDefinition.java`, "package net.minecraft.client.model.geom.builders; import net.minecraft.client.model.geom.PartPose; public class PartDefinition { public PartDefinition addOrReplaceChild(String n, CubeListBuilder c, PartPose p) { return this; } }");
  put(`${G}/builders/LayerDefinition.java`, "package net.minecraft.client.model.geom.builders; public class LayerDefinition { public static LayerDefinition create(MeshDefinition m, int w, int h) { return null; } }");
  put("com/example/glowmod/client/model/GlowBugModel.java", `package com.example.glowmod.client.model;
import net.minecraft.client.model.geom.PartPose;
import net.minecraft.client.model.geom.builders.*;
public class GlowBugModel {
  public static LayerDefinition createBodyLayer() {
    MeshDefinition mesh = new MeshDefinition();
    PartDefinition root = mesh.getRoot();
    root.addOrReplaceChild("body", CubeListBuilder.create().texOffs(0, 0).addBox(-3F, -3F, -3F, 6F, 6F, 6F), PartPose.offset(0F, 21F, 0F));
    root.addOrReplaceChild("wing", CubeListBuilder.create().texOffs(0, 12).addBox(-4F, 0F, 0F, 8F, 0F, 4F), PartPose.offset(0F, 18F, 1F));
    return LayerDefinition.create(mesh, 32, 32);
  }
}`);
  const files = [];
  const walk = (d) => { for (const e of fs.readdirSync(d, { withFileTypes: true })) { const f = path.join(d, e.name); if (e.isDirectory()) walk(f); else files.push(f); } };
  walk(src);
  execFileSync("javac", ["-d", out, ...files], { stdio: "ignore" });
  const z = new AdmZip();
  z.addFile("fabric.mod.json", Buffer.from('{"id":"glowmod"}'));
  z.addFile("com/example/glowmod/client/model/GlowBugModel.class", fs.readFileSync(path.join(out, "com/example/glowmod/client/model/GlowBugModel.class")));
  z.addFile("assets/glowmod/textures/entity/glow_bug.png", PNG);
  z.writeZip(path.join(mods, "glowmod.jar"));
  javaModel = true;
}

const IM = await import(path.join(ROOT, "backend", "icon-models.js"));
const version = javaModel ? "26.4.1" : "1.21.4";
const fallbackJar = path.join(tmp, "client.jar");
if (!javaModel) { const j = new AdmZip(); j.addFile("assets/minecraft/blockstates/stone.json", Buffer.from("{}")); j.writeZip(fallbackJar); }
IM.configure({
  dataDir: path.join(tmp, "data"), log: () => { },
  findClientJar: () => (javaModel ? CLIENT : fallbackJar), instanceRoot: () => path.join(tmp, "inst"),
  enabledResourcePacks: () => [], projectOf: () => null, devModRoots: () => [], downloadedVersions: () => [version],
});
const list = await IM.listModels({ profileId: 1, version, kinds: ["entity"], vanilla: false, limit: 100 });
const ids = (list.items || []).map(i => i.id).sort();
check("a GeckoLib mod's mob is in the list, under the mod's namespace", ids.includes("entity:geomod:rock_crab"), true);
check("but not the geometry of an item it holds", ids.includes("entity:geomod:crab_claw"), false);
const crab = await IM.describeEntity({ profileId: 1, version, name: "geomod:rock_crab" });
check("it can be drawn: its box, wearing its own texture", [crab.kind, crab.elements && crab.elements.length, crab.texture, crab.textures && crab.textures[0] && crab.textures[0].width],
  ["elements", 1, "assets/geomod/textures/entity/rock_crab.png", 32]);
check("with its other skin offered as a variant", (crab.variants || []).map(v => v.path).sort(),
  ["assets/geomod/textures/entity/rock_crab.png", "assets/geomod/textures/entity/rock_crab_mossy.png"]);
const mossy = await IM.describeEntity({ profileId: 1, version, name: "geomod:rock_crab", texture: "assets/geomod/textures/entity/rock_crab_mossy.png" });
check("and picking that skin puts it on", mossy.texture, "assets/geomod/textures/entity/rock_crab_mossy.png");

if (javaModel) {
  check("a mod's Java model is in the list too, named for its class", ids.includes("entity:glowmod:glow_bug"), true);
  const bug = await IM.describeEntity({ profileId: 1, version, name: "glowmod:glow_bug" });
  // What the same definition gives built directly.
  const root = new JPart(null, JPose.ZERO);
  root.addOrReplaceChild("body", new JCubes().texOffs(0, 0).addBox({ x: -3, y: -3, z: -3, w: 6, h: 6, d: 6 }), new JPose(0, 21, 0));
  root.addOrReplaceChild("wing", new JCubes().texOffs(0, 12).addBox({ x: -4, y: 0, z: 0, w: 8, h: 0, d: 4 }), new JPose(0, 18, 1));
  const want = flatten(new JLayer(new JMesh(root), 32, 32));
  check("run against the real client, it comes out as its definition says", round({ elements: bug.elements || [] }), round(want));
  check("wearing the texture named for it", bug.texture, "assets/glowmod/textures/entity/glow_bug.png");
} else {
  console.log("ok   (the Java model part was skipped: no cached 26.4.1 client or no javac)");
}

fs.rmSync(tmp, { recursive: true, force: true });
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
