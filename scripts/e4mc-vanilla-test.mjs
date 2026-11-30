// Does a name of ours reach an e4mc share the way the real game connects?
//
// Run by .github/workflows/e4mc-test.yml on a runner with ordinary network
// (QUIC and plain DNS), never by the release build. Three parts:
//
//  1. What the GAME puts in its handshake after following a name's SRV
//     record: the real Minecraft client's own resolver classes (26.x ships
//     unobfuscated), called on each name given in NAMES.
//  2. A live e4mc share, opened through our quiclime sidecar in front of a
//     tiny fake server, pinged with e4mc's name exactly and with the same
//     name plus a trailing dot.
//  3. Each name in NAMES pinged with exactly the host the game would send.
//
//   NAMES="latest-release.tgdoescode.redstonemc.net"   names to try in 1 and 3
import fs from "fs";
import path from "path";
import net from "net";
import { execFileSync } from "child_process";
import e4mc from "../backend/e4mc.js";

const say = (...a) => console.log("[e4mc-test]", ...a);
const WORK = path.resolve(process.env.WORK_DIR || "e4mc-test-work");
fs.mkdirSync(WORK, { recursive: true });
const NAMES = (process.env.NAMES || "").split(/[\s,]+/).filter(Boolean);

// ── a Minecraft status ping, written out byte by byte ──
const varint = (n) => { const b = []; do { let x = n & 0x7f; n >>>= 7; if (n) x |= 0x80; b.push(x); } while (n); return Buffer.from(b); };
const str = (s) => { const b = Buffer.from(s, "utf8"); return Buffer.concat([varint(b.length), b]); };
const packet = (id, body) => { const p = Buffer.concat([varint(id), body]); return Buffer.concat([varint(p.length), p]); };
function readVarint(buf, at) { let n = 0, shift = 0, b; do { if (at >= buf.length) return null; b = buf[at++]; n |= (b & 0x7f) << shift; shift += 7; } while (b & 0x80); return [n, at]; }

// Connect to `connectHost:port`, but say `handshakeHost` in the handshake --
// the two differ exactly when the game has followed an SRV record.
function ping(connectHost, port, handshakeHost, timeoutMs = 10000) {
  return new Promise((resolve) => {
    const sock = net.connect(port, connectHost);
    let buf = Buffer.alloc(0), done = false;
    const end = (r) => { if (done) return; done = true; sock.destroy(); resolve(r); };
    sock.setTimeout(timeoutMs, () => end({ ok: false, why: "timed out" }));
    sock.on("error", (e) => end({ ok: false, why: e.message }));
    sock.on("close", () => end({ ok: false, why: "closed with nothing said", raw: buf.toString("utf8").slice(0, 300) }));
    sock.on("connect", () => {
      const port2 = Buffer.alloc(2); port2.writeUInt16BE(port);
      sock.write(packet(0, Buffer.concat([varint(769), str(handshakeHost), port2, varint(1)])));
      sock.write(packet(0, Buffer.alloc(0)));
    });
    sock.on("data", (d) => {
      buf = Buffer.concat([buf, d]);
      const len = readVarint(buf, 0); if (!len) return;
      if (buf.length < len[1] + len[0]) return;
      const id = readVarint(buf, len[1]);
      const sl = readVarint(buf, id[1]);
      const text = buf.slice(sl[1], sl[1] + sl[0]).toString("utf8");
      // A status reply is packet 0 with JSON; a refusal is a disconnect.
      // Reached means OUR server answered: e4mc's own "Unknown server" is a
      // status reply too, so being answered at all proves nothing.
      end({ ok: id[0] === 0 && text.includes("REDSTONE-E4MC-TEST-OK"), packet: id[0], text: text.replace(/\s+/g, " ").slice(0, 400) });
    });
  });
}

// ── 1. the game's own resolver ──
async function gameResolver() {
  const get = async (u) => { const r = await fetch(u); if (!r.ok) throw new Error(`${u}: HTTP ${r.status}`); return r; };
  const manifest = await (await get("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json")).json();
  const id = process.env.MC_VERSION || manifest.latest.release;
  const v = manifest.versions.find(x => x.id === id);
  const json = await (await get(v.url)).json();
  say(`Minecraft ${id}`);
  const libs = path.join(WORK, "libs"); fs.mkdirSync(libs, { recursive: true });
  const cp = [];
  const dl = async (url, to) => { if (!fs.existsSync(to)) fs.writeFileSync(to, Buffer.from(await (await get(url)).arrayBuffer())); cp.push(to); };
  await dl(json.downloads.client.url, path.join(libs, "client.jar"));
  for (const l of json.libraries || []) {
    const a = l.downloads && l.downloads.artifact;
    if (!a || !a.url || /natives/.test(a.path)) continue;
    await dl(a.url, path.join(libs, a.path.replace(/\//g, "_")));
  }
  // Which host the connect screen hands the handshake: read off its bytecode,
  // so this is the game's own answer and not a memory of it.
  try {
    const list = execFileSync("jar", ["tf", path.join(libs, "client.jar")], { encoding: "utf8", maxBuffer: 1 << 28 });
    const cls = list.split("\n").filter(n => /net\/minecraft\/client\/gui\/screens\/ConnectScreen.*\.class$/.test(n)).map(n => n.replace(/\.class$/, "").replace(/\//g, "."));
    for (const c of cls) {
      const code = execFileSync("javap", ["-c", "-p", "-cp", path.join(libs, "client.jar"), c], { encoding: "utf8", maxBuffer: 1 << 26 });
      const lines = code.split("\n").filter(l => /getHostName|getHostString|initiateServerbound|ClientIntentionPacket/.test(l));
      if (lines.length) say(`${c}:\n` + lines.map(l => "    " + l.trim()).join("\n"));
    }
  } catch (e) { say("could not read ConnectScreen:", e.message); }
  const src = path.join(WORK, "Resolve.java");
  fs.writeFileSync(src, `
import net.minecraft.client.multiplayer.resolver.*;
public class Resolve {
  public static void main(String[] a) {
    for (String host : a) {
      ServerAddress addr = ServerAddress.parseString(host);
      java.util.Optional<ResolvedServerAddress> r = ServerNameResolver.DEFAULT.resolveAddress(addr);
      if (r.isEmpty()) { System.out.println("RESOLVED " + host + " | (nothing)"); continue; }
      java.net.InetSocketAddress s = r.get().asInetSocketAddress();
      System.out.println("RESOLVED " + host + " | " + r.get().getHostName() + " | " + s.getAddress().getHostAddress() + " | " + r.get().getPort());
    }
  }
}`);
  const classpath = cp.join(path.delimiter);
  execFileSync("javac", ["-cp", classpath, "-d", WORK, src], { stdio: "inherit" });
  const out = execFileSync("java", ["-cp", WORK + path.delimiter + classpath, "Resolve", ...NAMES], { encoding: "utf8" });
  const map = {};
  for (const line of out.split("\n")) {
    const m = /^RESOLVED (\S+) \| (.*?)(?: \| (\S+) \| (\d+))?$/.exec(line.trim());
    if (!m) continue;
    say(`the game resolves ${m[1]} to handshake host ${JSON.stringify(m[2])}, address ${m[3] || "-"}, port ${m[4] || "-"}`);
    if (m[3]) map[m[1]] = { host: m[2], ip: m[3], port: Number(m[4]) };
  }
  return map;
}

// ── 2. a live e4mc share in front of a fake server ──
function fakeServer() {
  return new Promise((resolve) => {
    const srv = net.createServer((s) => {
      let buf = Buffer.alloc(0), stage = 0;
      s.on("error", () => {});
      s.on("data", (d) => {
        buf = Buffer.concat([buf, d]);
        for (;;) {
          const len = readVarint(buf, 0); if (!len || buf.length < len[1] + len[0]) return;
          const body = buf.slice(len[1], len[1] + len[0]); buf = buf.slice(len[1] + len[0]);
          const id = readVarint(body, 0)[0];
          if (stage === 0 && id === 0) { stage = 1; continue; }
          if (stage === 1 && id === 0) {
            s.write(packet(0, str(JSON.stringify({ version: { name: "test", protocol: 769 }, players: { max: 1, online: 0 }, description: { text: "REDSTONE-E4MC-TEST-OK" } }))));
          } else if (id === 1) { s.write(packet(1, body.slice(1))); s.end(); }
        }
      });
    });
    srv.listen(0, "127.0.0.1", () => resolve(srv));
  });
}

const results = [];
const record = (what, r) => { results.push({ what, ok: r.ok }); say(`${r.ok ? "REACHED" : "REFUSED"}  ${what}  ->  ${r.ok ? r.text : (r.why || r.text)}`); };

let resolved = {};
if (NAMES.length) {
  try { resolved = await gameResolver(); } catch (e) { say("the game's resolver could not be run:", e.message); }
}

const srv = await fakeServer();
// The ping itself, against the fake server directly: if this does not come
// back REACHED, nothing below means anything.
record("self-check: the fake server, directly", await ping("127.0.0.1", srv.address().port, "anything.example"));
if (process.env.SELFTEST) { srv.close(); process.exit(0); }
const relay = await e4mc.pickRelay();
say(`e4mc relay: ${relay.host}:${relay.port} (${relay.from})`);
let session = null;
try {
  session = await e4mc.share({ localPort: srv.address().port, relay, exe: process.env.QUICLIME || undefined });
  say(`e4mc share open: ${session.domain}`);
  await new Promise(r => setTimeout(r, 2000));
  record(`e4mc name, as given (${session.domain})`, await ping(session.domain, 25565, session.domain));
  record(`e4mc name with a trailing dot (${session.domain}.)`, await ping(session.domain, 25565, session.domain + "."));
  record(`e4mc name in capitals`, await ping(session.domain, 25565, session.domain.toUpperCase()));
} catch (e) { say("the e4mc share could not be opened:", e.message); }

// ── 3. our names, the way the game would send them ──
for (const name of NAMES) {
  const r = resolved[name];
  if (!r) { say(`${name}: the game found nothing to connect to`); continue; }
  record(`${name} as the game sends it (${JSON.stringify(r.host)} to ${r.ip}:${r.port})`, await ping(r.ip, r.port, r.host));
}

try { session && session.close && session.close(); } catch { /* going */ }
srv.close();
say("RESULTS " + JSON.stringify(results));
setTimeout(() => process.exit(0), 500);
