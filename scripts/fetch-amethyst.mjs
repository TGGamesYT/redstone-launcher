// Puts Amethyst (AngelAuraMC's continuation of PojavLauncher) into the
// Android app, as the library module `:amethyst` (src-tauri/gen/android/amethyst).
// It is what runs the game on a phone: its Java for Android, its renderers
// (MobileGlues, ANGLE, Zink...), its LWJGL and its touch controls.
//
//   node scripts/fetch-amethyst.mjs
//
// It takes Amethyst's LATEST RELEASE every time it runs:
//   - its source at that release's tag (the Java code, resources, and the
//     prebuilt libraries it keeps in its repository), built here as a library
//     instead of an app, and
//   - the release's APK, for the parts its own CI builds separately and puts
//     only in the APK: its launcher natives (libpojavexec and the rest) and
//     the Java runtimes it bundles.
//
// AMETHYST_TAG pins a tag; AMETHYST_APK uses an APK already on disk;
// GITHUB_TOKEN is used for the GitHub API when set (the CI sets it).
// AMETHYST_REQUIRE_APK=1 makes a missing APK an error (the CI sets it: an
// APK without Amethyst's natives builds but cannot start a game).
import fs from "fs";
import path from "path";
import { execFileSync } from "child_process";
import { fileURLToPath } from "url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const android = path.join(root, "src-tauri", "gen", "android");
const work = path.join(root, ".amethyst");
const REPO = "AngelAuraMC/Amethyst-Android";
const say = (m) => console.log(`[amethyst] ${m}`);
const run = (cmd, args, opts = {}) => execFileSync(cmd, args, { stdio: "inherit", ...opts });

async function api(p) {
  const headers = { "Accept": "application/vnd.github+json", "User-Agent": "redstone-launcher-build" };
  if (process.env.GITHUB_TOKEN) headers.Authorization = `Bearer ${process.env.GITHUB_TOKEN}`;
  const r = await fetch(`https://api.github.com/repos/${REPO}/${p}`, { headers });
  if (!r.ok) throw new Error(`GitHub API ${p}: HTTP ${r.status}`);
  return r.json();
}

// The newest release: from the API, or else the highest release-looking tag.
async function latest() {
  if (process.env.AMETHYST_TAG) return { tag: process.env.AMETHYST_TAG, assets: [] };
  try {
    const rel = await api("releases/latest");
    return { tag: rel.tag_name, assets: rel.assets || [] };
  } catch (e) {
    say(`${e.message}; finding the newest tag with git instead`);
    const out = execFileSync("git", ["ls-remote", "--tags", "--refs", `https://github.com/${REPO}`]).toString();
    // Amethyst's own releases are plain x.y.z; the v-prefixed tags and the
    // flower names are PojavLauncher's, which the repository still carries.
    const tags = out.split("\n").map(l => l.split("refs/tags/")[1]).filter(Boolean)
      .filter(t => /^\d+(\.\d+)+$/.test(t));
    const key = (t) => t.split(".").map(n => n.padStart(6, "0")).join(".");
    tags.sort((a, b) => key(a).localeCompare(key(b)));
    if (!tags.length) throw new Error("No Amethyst release tag found");
    return { tag: tags[tags.length - 1], assets: [] };
  }
}

const copy = (a, b) => fs.cpSync(a, b, { recursive: true, force: true });
function patch(file, from, to) {
  const s = fs.readFileSync(file, "utf8");
  if (s.includes(to)) return;
  if (!s.includes(from)) throw new Error(`${path.relative(work, file)} has changed upstream: could not find\n${from}`);
  fs.writeFileSync(file, s.replace(from, to));
}

async function getApk(assets) {
  if (process.env.AMETHYST_APK) return process.env.AMETHYST_APK;
  const apks = assets.filter(a => /\.apk$/i.test(a.name));
  // The release build, not the debug one.
  const pick = apks.find(a => /release/i.test(a.name) && !/debug/i.test(a.name)) || apks.find(a => !/debug/i.test(a.name)) || apks[0];
  if (!pick) return null;
  const dest = path.join(work, pick.name);
  if (!fs.existsSync(dest)) {
    say(`downloading ${pick.name}`);
    const r = await fetch(pick.browser_download_url, { headers: { "User-Agent": "redstone-launcher-build" } });
    if (!r.ok) throw new Error(`${pick.name}: HTTP ${r.status}`);
    fs.writeFileSync(dest, Buffer.from(await r.arrayBuffer()));
  }
  return dest;
}

const { tag, assets } = await latest();
say(`latest release: ${tag}`);
fs.mkdirSync(work, { recursive: true });
const src = path.join(work, `src-${tag}`);
if (!fs.existsSync(path.join(src, ".git"))) {
  fs.rmSync(src, { recursive: true, force: true });
  run("git", ["clone", "--depth", "1", "--branch", tag, `https://github.com/${REPO}`, src]);
  if (fs.readFileSync(path.join(src, ".gitmodules"), "utf8").includes("androidnsbypass")) {
    run("git", ["-C", src, "submodule", "update", "--init", "--depth", "1", "androidnsbypass"]);
  }
}

// ── :amethyst, the launcher app turned into a library ──
const mod = path.join(android, "amethyst");
fs.rmSync(mod, { recursive: true, force: true });
const app = path.join(src, "app_pojavlauncher");
fs.mkdirSync(path.join(mod, "src", "main"), { recursive: true });
for (const d of fs.readdirSync(path.join(app, "src", "main"))) {
  if (d === "jni") continue;   // its natives come prebuilt from the release APK
  copy(path.join(app, "src", "main", d), path.join(mod, "src", "main", d));
}
if (fs.existsSync(path.join(app, "libs"))) copy(path.join(app, "libs"), path.join(mod, "libs"));
// Some of its prebuilt AARs share one package name (the LWJGL natives for
// 3.3.3 and 3.4.1), which newer Android build tools refuse. They only carry
// native libraries, so each later one gets a package of its own.
{
  const seen = new Set();
  const libsDir = path.join(mod, "libs");
  for (const f of fs.existsSync(libsDir) ? fs.readdirSync(libsDir).filter(x => x.endsWith(".aar")).sort() : []) {
    const aar = path.join(libsDir, f);
    const manifest = execFileSync("unzip", ["-p", aar, "AndroidManifest.xml"]).toString();
    const pkg = (manifest.match(/package="([^"]+)"/) || [])[1];
    if (!pkg) continue;
    if (!seen.has(pkg)) { seen.add(pkg); continue; }
    const unique = `${pkg}.${f.replace(/\.aar$/, "").replace(/[^A-Za-z0-9]+/g, "_").toLowerCase()}`;
    const tmp = fs.mkdtempSync(path.join(work, "aar-"));
    fs.writeFileSync(path.join(tmp, "AndroidManifest.xml"), manifest.replace(`package="${pkg}"`, `package="${unique}"`));
    run("zip", ["-q", aar, "AndroidManifest.xml"], { cwd: tmp });
    fs.rmSync(tmp, { recursive: true, force: true });
    say(`${f}: package ${pkg} -> ${unique}`);
  }
}
for (const f of ["proguard-rules.pro"]) if (fs.existsSync(path.join(app, f))) fs.copyFileSync(path.join(app, f), path.join(mod, f));
const prefabBypass = path.join(src, "gradle", "prefab_bypass.gradle");
if (fs.existsSync(prefabBypass)) fs.copyFileSync(prefabBypass, path.join(mod, "prefab_bypass.gradle"));

// Point it at Redstone's instance in every process (see RedstoneBridge.java).
const javaDir = path.join(mod, "src", "main", "java", "net", "kdt", "pojavlaunch");
fs.copyFileSync(path.join(root, "android", "amethyst-bridge", "RedstoneBridge.java"), path.join(javaDir, "RedstoneBridge.java"));
patch(path.join(javaDir, "Tools.java"),
  "switchDemo(isDemoProfile(ctx));\n    }",
  "switchDemo(isDemoProfile(ctx));\n        RedstoneBridge.apply();\n    }");

// A library's resource ids are not constants, so a `switch` over them -- fine
// in Amethyst's own app -- does not compile here. Each one becomes an
// if/else chain. Only the plain shape (every case ends in `break;`, no
// fall-through, no default) is rewritten; anything else stops the build so
// it is looked at rather than guessed.
function unswitchResourceIds(file) {
  let s = fs.readFileSync(file, "utf8");
  const re = /switch\s*\(((?:[^()]|\([^()]*\))*)\)\s*\{/g;
  let out = "", at = 0, m, n = 0;
  while ((m = re.exec(s))) {
    // The body, to its matching brace.
    let depth = 1, i = m.index + m[0].length;
    for (; i < s.length && depth; i++) { if (s[i] === "{") depth++; else if (s[i] === "}") depth--; }
    const body = s.slice(m.index + m[0].length, i - 1);
    if (!/case\s+R\.\w+\.\w+\s*:/.test(body)) continue;
    const parts = body.split(/case\s+(R\.\w+\.\w+)\s*:/);
    if (parts[0].trim()) throw new Error(`${path.basename(file)}: unexpected code before the first case`);
    const branches = [];
    for (let k = 1; k < parts.length; k += 2) {
      const code = parts[k + 1].trim();
      if (!/break;\s*$/.test(code) || /\bdefault\s*:/.test(code)) throw new Error(`${path.basename(file)}: a switch on ${parts[k]} is not the plain shape`);
      branches.push(`if (__rid == ${parts[k]}) {\n${code.replace(/break;\s*$/, "")}\n}`);
    }
    out += s.slice(at, m.index) + `{ final int __rid = ${m[1]};\n${branches.join(" else ")}\n}`;
    at = i;
    re.lastIndex = i;
    n++;
  }
  if (n) { fs.writeFileSync(file, out + s.slice(at)); say(`${path.basename(file)}: ${n} switch(es) on resource ids rewritten`); }
}
const walk = (d) => fs.readdirSync(d, { withFileTypes: true }).flatMap(e => e.isDirectory() ? walk(path.join(d, e.name)) : [path.join(d, e.name)]);
for (const f of walk(path.join(mod, "src", "main", "java"))) {
  if (f.endsWith(".java") && /case\s+R\.\w+\.\w+\s*:/.test(fs.readFileSync(f, "utf8"))) unswitchResourceIds(f);
}

// Its manifest, merged into Redstone's: its activities, services and
// providers, but not its launcher entry, its own process for the launcher,
// or its name, icon and theme for the app.
{
  const mf = path.join(mod, "src", "main", "AndroidManifest.xml");
  let s = fs.readFileSync(mf, "utf8");
  s = s.replace(/\s+package="[^"]*"/, "");
  s = s.replace(/<intent-filter>\s*<action android:name="android\.intent\.action\.MAIN"\s*\/>\s*<category android:name="android\.intent\.category\.LAUNCHER"\s*\/>\s*<\/intent-filter>/g, "");
  s = s.replace(/<application([^>]*)>/, (m, attrs) => {
    const keep = attrs.replace(/\s+android:(process|icon|roundIcon|label|theme|allowBackup)="[^"]*"/g, "");
    return `<application${keep}>`;
  });
  fs.writeFileSync(mf, s);
}

// Prebuilt parts from the release APK: natives and bundled runtimes.
const apk = await getApk(assets).catch(e => { say(e.message); return null; });
if (apk) {
  const out = path.join(work, "apk");
  fs.rmSync(out, { recursive: true, force: true });
  run("unzip", ["-q", "-o", apk, "lib/*", "assets/*", "-d", out]);
  const libs = path.join(out, "lib");
  if (fs.existsSync(libs)) {
    for (const abi of fs.readdirSync(libs)) {
      if (!["arm64-v8a", "armeabi-v7a", "x86_64"].includes(abi)) continue;
      copy(path.join(libs, abi), path.join(mod, "src", "main", "jniLibs", abi));
    }
  }
  if (fs.existsSync(path.join(out, "assets"))) copy(path.join(out, "assets"), path.join(mod, "src", "main", "assets"));
  say(`natives and runtimes from ${path.basename(apk)}`);
} else if (process.env.AMETHYST_REQUIRE_APK) {
  throw new Error("No Amethyst release APK: the app would build but could not start a game");
} else {
  say("WARNING: no release APK -- this build will not have Amethyst's natives or bundled Java");
}

const v = tag.replace(/[^\w.\-]/g, "");
fs.writeFileSync(path.join(mod, "build.gradle"), `// Generated by scripts/fetch-amethyst.mjs from Amethyst ${tag}. Do not edit.
plugins { id 'com.android.library' }

android {
    namespace 'net.kdt.pojavlaunch'
    compileSdk = 37
    defaultConfig {
        minSdk 26
        multiDexEnabled true
        buildConfigField "String", "VERSION_NAME", '"amethyst-${v}"'
        resValue 'string', 'curseforge_api_key', '${(process.env.CURSEFORGE_API_KEY || "").replace(/'/g, "")}'
        resValue 'string', 'app_short_name', 'Redstone Launcher'
        resValue 'string', 'application_package', 'com.redstonelauncher.app'
        resValue 'string', 'storageProviderAuthorities', 'com.redstonelauncher.app.scoped.gamefolder'
        resValue 'string', 'shareProviderAuthority', 'com.redstonelauncher.app.scoped.controlfolder'
        consumerProguardFiles 'proguard-rules.pro'
    }
    compileOptions {
        sourceCompatibility JavaVersion.VERSION_1_8
        targetCompatibility JavaVersion.VERSION_1_8
    }
    buildFeatures {
        prefab true
        buildConfig true
        resValues true
    }
    lint { abortOnError false }
}

dependencies {
${(() => {
  const g = fs.readFileSync(path.join(app, "build.gradle"), "utf8");
  const block = g.slice(g.indexOf("\ndependencies {") + 15, g.indexOf("\n}", g.indexOf("\ndependencies {")));
  return block.split("\n").filter(l => /^\s*(implementation|api)\b/.test(l)).join("\n");
})()}
}
${fs.existsSync(prefabBypass) ? "apply from: 'prefab_bypass.gradle'" : ""}
`);

// ── :androidnsbypass, which it depends on ──
// (Releases before it existed get an empty stand-in, so the project's
// settings can name it either way.)
const ns = path.join(android, "androidnsbypass");
fs.rmSync(ns, { recursive: true, force: true });
if (fs.existsSync(path.join(src, "androidnsbypass", "build.gradle.kts"))) {
  copy(path.join(src, "androidnsbypass"), ns);
  for (const f of ["settings.gradle.kts", "gradlew", "gradlew.bat", "gradle"]) fs.rmSync(path.join(ns, f), { recursive: true, force: true });
} else {
  fs.mkdirSync(path.join(ns, "src", "main"), { recursive: true });
  fs.writeFileSync(path.join(ns, "build.gradle"), "plugins { id 'com.android.library' }\nandroid { namespace 'dev.alexytomi.androidnsbypass'; compileSdk = 37 }\n");
  fs.writeFileSync(path.join(ns, "src", "main", "AndroidManifest.xml"), '<manifest xmlns:android="http://schemas.android.com/apk/res/android" />\n');
}

fs.writeFileSync(path.join(android, "amethyst.properties"), `tag=${tag}\napk=${apk ? path.basename(apk) : ""}\n`);
say(`ready: :amethyst from ${tag}`);
