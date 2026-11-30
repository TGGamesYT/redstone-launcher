#!/usr/bin/env node
// Redstone Relay — full ICE-style NAT traversal for the Redstone Launcher.
//
// One public Minecraft port (default 25565) serves EVERY shared server/world.
// The relay reads each incoming client's Minecraft handshake, takes the
// hostname it connected to (<sub>.redstonemc.net) and routes the connection to
// whichever launcher has registered that subdomain over an authenticated TLS
// control channel. Unknown/offline subdomains get a friendly placeholder in the
// server list instead of a raw connection error.
//
// Hosts prove ownership of a premium Minecraft account with Mojang's
// hasJoined challenge, and may only claim <username>.redstonemc.net or
// <name>.<username>.redstonemc.net (admins listed in admins.json can claim any).
//
// UFW-friendly: only the public MC port + the control port need to be open.
// See README.md for deployment (certbot, systemd, nginx notes).

import net from "net";
import tls from "tls";
import fs from "fs";
import https from "https";
import crypto from "crypto";
import dns from "dns";
import path from "path";
import { fileURLToPath } from "url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));

// Everything about this relay that is not in the repository: the admin
// password, the Cloudflare token, who may change them. It used to be
// scattered across environment variables, admin-password.txt and the
// defaults baked in below; config.js holds it in one file now and brings
// what was already on disk in by itself. Environment variables still win,
// so nothing running today changes behaviour.
import config from "./config.js";

const CONTROL_PORT = parseInt(process.env.RELAY_CONTROL_PORT || "47238", 10);
const MC_PORT = parseInt(process.env.RELAY_MC_PORT || "25565", 10);
const DOMAIN = process.env.RELAY_DOMAIN || "redstonemc.net";
const TLS_KEY = process.env.RELAY_TLS_KEY || `/etc/letsencrypt/live/${DOMAIN}/privkey.pem`;
const TLS_CERT = process.env.RELAY_TLS_CERT || `/etc/letsencrypt/live/${DOMAIN}/fullchain.pem`;
const OFFLINE_ICON = process.env.RELAY_OFFLINE_ICON || path.join(__dirname, "offline-icon.png");
const ADMINS_FILE = process.env.RELAY_ADMINS || path.join(__dirname, "admins.json");
const STATE_FILE = process.env.RELAY_STATE || path.join(__dirname, "relay-state.json");
const RECENT_MS = 30 * 24 * 60 * 60 * 1000; // "used in the last month"

function log(...a) { console.log(new Date().toISOString(), ...a); }

// The relay must never die from one bad connection (a client force-disconnecting
// on app close, an old/incompatible client speaking a different protocol, a
// Cloudflare hiccup, …). Log and keep serving everyone else.
process.on("uncaughtException", (err) => { try { log("[uncaught]", err && err.stack || err); } catch { /* ignore */ } });
process.on("unhandledRejection", (err) => { try { log("[unhandled]", err && err.stack || err); } catch { /* ignore */ } });

// ───────────────────────── control mux protocol ─────────────────────────
// HTTP (13): a host registers its resource pack for public hosting. Packs are
// served on the SAME public port as Minecraft (25565) — a Minecraft handshake
// never begins with an HTTP method, so we can tell the two apart from the first
// bytes and route by the token in the request URL. No extra port to open.
const T = { HELLO: 1, CHALLENGE: 2, AUTH: 3, WELCOME: 4, ERROR: 5, OPEN: 6, DATA: 7, CLOSE: 8, PING: 9, PONG: 10, DIRECT: 11, DOMAINS: 12, HTTP: 13, SYNC: 14, SYNC_DATA: 15, SEEN: 16, SEEN_DATA: 17, SUGGEST: 18, SUGGEST_DATA: 19, ADMIN: 20, ADMIN_DATA: 21, THEME: 22, THEME_DATA: 23, ALIAS: 24, ALIAS_DATA: 25, CLOUD: 26, CLOUD_DATA: 27 };

// URL token (the "random safety token" in the pack path) -> the host serving it.
const packRoutes = new Map();

// Cloudflare DNS (optional). When a host reports a working UPnP public endpoint,
// we point <sub>.redstonemc.net straight at the host's IP so players connect
// DIRECTLY (no relay hop, no latency penalty). Without it, the wildcard record
// keeps *.redstonemc.net on the VPS and the relay tunnel carries the traffic.
const CF = {
  // Read each time rather than captured at start, so setting it in the admin
  // panel takes effect on a relay that is already running.
  get token() { return config.get("cloudflareToken") || ""; },
  get enabled() { return !!this.token; },
};
function cfRequest(method, apiPath, body) {
  return new Promise((resolve, reject) => {
    const data = body ? JSON.stringify(body) : null;
    const req = https.request({
      host: "api.cloudflare.com", path: "/client/v4" + apiPath, method,
      headers: { "Authorization": `Bearer ${CF.token}`, "Content-Type": "application/json", ...(data ? { "Content-Length": Buffer.byteLength(data) } : {}) },
    }, (res) => { let d = ""; res.on("data", c => d += c); res.on("end", () => { try { resolve(JSON.parse(d)); } catch { resolve(null); } }); });
    req.on("error", reject);
    if (data) req.write(data);
    req.end();
  });
}
// Zones (domains) the token can use — cached briefly. Paginates so all domains
// show up (a token with All-Zones DNS edit lists every zone).
let cfZonesCache = null, cfZonesAt = 0;
async function cfListZones() {
  if (!CF.enabled) return [];
  if (cfZonesCache && Date.now() - cfZonesAt < 120000) return cfZonesCache;
  const zones = [];
  for (let page = 1; page <= 10; page++) {
    const res = await cfRequest("GET", `/zones?per_page=50&page=${page}`);
    if (!res || res.success === false) {
      log("Cloudflare /zones failed — token likely needs 'Zone:Read'. Response:", JSON.stringify(res?.errors || res));
      break;
    }
    for (const z of (res.result || [])) zones.push({ id: z.id, name: z.name });
    const ti = res.result_info;
    if (!ti || page >= (ti.total_pages || 1)) break;
  }
  cfZonesCache = zones; cfZonesAt = Date.now();
  log("Cloudflare zones available:", zones.map(z => z.name).join(", ") || "(none)");
  return cfZonesCache;
}
async function cfZoneIdFor(domain) {
  return (await cfListZones()).find(z => z.name === domain)?.id || null;
}
// Point a full hostname's A record at an IP (in whichever zone owns it).
async function cfPointDirect(fullHost, domain, ip) {
  const zoneId = await cfZoneIdFor(domain);
  if (!zoneId) return null;
  const existing = await cfRequest("GET", `/zones/${zoneId}/dns_records?type=A&name=${encodeURIComponent(fullHost)}`);
  for (const r of (existing?.result || [])) { try { await cfRequest("DELETE", `/zones/${zoneId}/dns_records/${r.id}`); } catch { /* ignore */ } }
  const res = await cfRequest("POST", `/zones/${zoneId}/dns_records`, { type: "A", name: fullHost, content: ip, ttl: 60, proxied: false });
  return res?.result?.id ? { id: res.result.id, zoneId } : null;
}
async function cfRemoveDirect(rec) { if (!rec) return; try { await cfRequest("DELETE", `/zones/${rec.zoneId}/dns_records/${rec.id}`); } catch { /* ignore */ } }

// ── Pointing one of our names at somebody else's ───────────────────────────
//
// The launcher can share a world through this relay or through e4mc's. With
// e4mc the tunnel is theirs and so is the hostname they assign -- but the name
// a person gives their friends should still be one of ours, so that name is
// made to point at theirs.
//
// A CNAME is what does that, and it carries the whole answer: whatever their
// name resolves to, ours resolves to the same. The port is the part a CNAME
// cannot carry, so when their server is not on the default port an SRV record
// is added beside it -- which is exactly what SRV is for, and what the game
// looks up before it connects.
async function cfDeleteByName(zoneId, type, fullName) {
  const existing = await cfRequest("GET", `/zones/${zoneId}/dns_records?type=${type}&name=${encodeURIComponent(fullName)}`);
  for (const r of (existing?.result || [])) {
    try { await cfRequest("DELETE", `/zones/${zoneId}/dns_records/${r.id}`); } catch { /* ignore */ }
  }
}

async function cfPointAlias(fullHost, domain, target, port) {
  const zoneId = await cfZoneIdFor(domain);
  if (!zoneId) return { ok: false, error: "This relay cannot edit that domain's DNS." };
  const srvName = `_minecraft._tcp.${fullHost}`;
  // Whatever was there before goes first, A records included: a name cannot be
  // both a CNAME and an A record, and it may have been pointed straight at a
  // host by the direct-connect path.
  await cfDeleteByName(zoneId, "A", fullHost);
  await cfDeleteByName(zoneId, "AAAA", fullHost);
  await cfDeleteByName(zoneId, "CNAME", fullHost);
  await cfDeleteByName(zoneId, "SRV", srvName);

  const made = await cfRequest("POST", `/zones/${zoneId}/dns_records`, {
    type: "CNAME", name: fullHost, content: target, ttl: 60, proxied: false,
  });
  if (!made?.result?.id) {
    return { ok: false, error: (made?.errors?.[0]?.message) || "The name could not be pointed there." };
  }
  let srv = null;
  if (Number(port) && Number(port) !== 25565) {
    const res = await cfRequest("POST", `/zones/${zoneId}/dns_records`, {
      type: "SRV", name: srvName, ttl: 60,
      data: { service: "_minecraft", proto: "_tcp", name: fullHost, priority: 0, weight: 5, port: Number(port), target },
    });
    srv = res?.result?.id ? { port: Number(port), target } : null;
    if (!srv) log("SRV for", srvName, "failed:", JSON.stringify(res?.errors || res));
  }
  return { ok: true, host: fullHost, target, srv };
}

async function cfClearAlias(fullHost, domain) {
  const zoneId = await cfZoneIdFor(domain);
  if (!zoneId) return { ok: false, error: "This relay cannot edit that domain's DNS." };
  await cfDeleteByName(zoneId, "A", fullHost);
  await cfDeleteByName(zoneId, "AAAA", fullHost);
  await cfDeleteByName(zoneId, "CNAME", fullHost);
  await cfDeleteByName(zoneId, "SRV", `_minecraft._tcp.${fullHost}`);
  return { ok: true };
}

// An SRV record sending <fullHost> to `target`:`port`.
async function cfPointSrv(fullHost, domain, target, port) {
  const zoneId = await cfZoneIdFor(domain);
  if (!zoneId) return { ok: false, error: "This relay cannot edit that domain's DNS." };
  const res = await cfRequest("POST", `/zones/${zoneId}/dns_records`, {
    type: "SRV", name: `_minecraft._tcp.${fullHost}`, ttl: 60,
    data: { service: "_minecraft", proto: "_tcp", name: fullHost, priority: 0, weight: 5, port: Number(port) || 25565, target },
  });
  return res?.result?.id ? { ok: true } : { ok: false, error: (res?.errors?.[0]?.message) || "Cloudflare would not make the SRV record." };
}

// `who` is the Mojang-VERIFIED profile this connection proved, so the same
// rule the tunnel uses decides which names may be touched: nothing a client
// says about itself is read here.
async function handleAlias(req, who, isAdmin) {
  const op = String(req?.op || "");
  const sub = subLabelSafe(req?.subdomain);
  // Every request is said in the log, refusals included: "the server logs
  // nothing" left no way to tell a refusal from a request that never came.
  const refuse = (error) => { log(`alias: ${who && who.name} asked to ${op || "?"} ${sub || "(no name)"} -- refused: ${error}`); return { ok: false, error }; };
  if (!sub) return refuse("No name was given.");
  if (!isAdmin && !nonAdminSubAllowed(sub, who.name)) {
    return refuse(`${sub} is not yours to point anywhere.`);
  }
  // Which domain: the relay's own, or for an admin any domain this relay's
  // DNS token manages -- the same rule as a tunnel's.
  let domain = DOMAIN;
  const askedDomain = String(req?.domain || "").trim().toLowerCase();
  if (askedDomain && askedDomain !== DOMAIN) {
    if (!isAdmin) return refuse("Only an admin can use another domain.");
    const zones = CF.enabled ? (await cfListZones()).map(z => z.name) : [];
    if (!zones.includes(askedDomain)) return refuse(`${askedDomain} is not a domain this relay manages.`);
    domain = askedDomain;
  }
  const fullHost = `${sub}.${domain}`;
  if (op === "clear") {
    log(`alias: ${who && who.name} cleared ${fullHost}`);
    if (typeof rememberName === "function") rememberName(fullHost, who);
    if (CF.enabled) { try { await cfClearAlias(fullHost, domain); } catch { /* the wildcard covers it */ } }
    return { ok: true };
  }
  if (op !== "set") return refuse(`Unknown alias op "${op}".`);

  const target = String(req?.host || "").trim().toLowerCase();
  // A hostname, and nothing that could be anything else. This becomes a DNS
  // record, so it is checked rather than trusted.
  if (!/^[a-z0-9]([a-z0-9-]*[a-z0-9])?(\.[a-z0-9]([a-z0-9-]*[a-z0-9])?)+$/.test(target) || target.length > 253) {
    return refuse("That is not a hostname this can point at.");
  }
  if (target.endsWith("." + DOMAIN) || target === DOMAIN || target.endsWith("." + domain) || target === domain) {
    return refuse("A name here cannot be pointed at itself.");
  }
  const port = Number(req?.port) || 25565;
  if (!Number.isInteger(port) || port < 1 || port > 65535) return refuse("That is not a port.");
  // The name e4mc knows the world by -- what goes in the handshake. The host
  // above may be the machine its SRV record points at, which is a different
  // name and one e4mc does not route by.
  const name = String(req?.name || target).trim().toLowerCase();
  if (!/^[a-z0-9]([a-z0-9-]*[a-z0-9])?(\.[a-z0-9]([a-z0-9-]*[a-z0-9])?)+$/.test(name) || name.length > 253) {
    return refuse("That is not a name this can send players to.");
  }
  // Not an open proxy: anybody else may only send players on to e4mc.
  if (!isAdmin && !(FORWARD_OK.test(name) && FORWARD_OK.test(target))) {
    return refuse("A name here can only be sent on to e4mc.");
  }
  // DNS only -- this relay never carries an e4mc share's traffic. Which kind
  // of record is the launcher's choice (Settings -> Advanced), so each can be
  // tried:
  //
  //   srv    _minecraft._tcp.<name> -> e4mc's name:port. The client connects
  //          straight to e4mc; what it puts in its handshake is then up to
  //          the client (vanilla is reported to keep the target's trailing
  //          dot, which e4mc may not accept).
  //   cname  <name> -> e4mc's name (plus SRV when the port is not 25565).
  //          The handshake carries the name the player typed.
  //   a      <name> -> the IPv4 address e4mc's name resolves to now. Same
  //          handshake as a CNAME; and it goes stale if e4mc's address moves.
  //
  // Whatever was on the name before is cleared first, so switching between
  // them in testing never leaves two kinds on one name.
  const mode = String(req?.mode || "srv").toLowerCase();
  if (!["srv", "cname", "a"].includes(mode)) return refuse(`Unknown DNS mode "${mode}".`);
  if (!CF.enabled) return refuse("This relay has no Cloudflare token, so it cannot point a name anywhere.");
  try { await cfClearAlias(fullHost, domain); } catch { /* made below or refused below */ }
  let r;
  if (mode === "srv") r = await cfPointSrv(fullHost, domain, name, port);
  else if (mode === "cname") r = await cfPointAlias(fullHost, domain, name, port);
  else {
    let ip = null;
    try { ip = (await dns.promises.resolve4(name))[0] || null; } catch { /* below */ }
    if (!ip) return refuse(`${name} has no IPv4 address to point at.`);
    const rec = await cfPointDirect(fullHost, domain, ip);
    r = rec ? { ok: true } : { ok: false, error: "Cloudflare would not make the A record." };
    if (rec && Number(port) !== 25565) {
      const srv = await cfPointSrv(fullHost, domain, fullHost, port);
      if (!srv.ok) log(`alias: SRV for the port of ${fullHost} failed: ${srv.error}`);
    }
  }
  if (!r || !r.ok) return refuse((r && r.error) || "The DNS record could not be made.");
  log(`alias: ${who && who.name} points ${fullHost} at ${name}${port !== 25565 ? ":" + port : ""} by ${mode.toUpperCase()} record`);
  if (typeof rememberName === "function") rememberName(fullHost, who);
  // What the world sees for it a few seconds later, asked of public DNS, so
  // "it still goes to our server" can be told apart: the record not there
  // yet, a resolver still holding the old answer, or the record working and
  // e4mc refusing the name the game sends (e4mc routes only its own names,
  // exactly as they appear in the handshake).
  setTimeout(() => { publicDnsReport(fullHost).catch(() => { /* only a report */ }); }, 8000);
  return { ok: true, host: fullHost, target: name, mode };
}

// How Cloudflare's public resolver answers for a name: A, CNAME and the
// Minecraft SRV record. Logged, nothing else.
async function publicDnsReport(fullHost) {
  const ask = async (name, type) => {
    try {
      const r = await fetch(`https://cloudflare-dns.com/dns-query?name=${encodeURIComponent(name)}&type=${type}`,
        { headers: { accept: "application/dns-json" }, signal: AbortSignal.timeout(8000) });
      const j = await r.json();
      return (j.Answer || []).filter(a => a.type === ({ A: 1, CNAME: 5, SRV: 33 })[type]).map(a => a.data).join(", ") || "none";
    } catch (e) { return `could not ask (${e && e.message || e})`; }
  };
  const [a, cname, srv] = await Promise.all([ask(fullHost, "A"), ask(fullHost, "CNAME"), ask(`_minecraft._tcp.${fullHost}`, "SRV")]);
  log(`alias: public DNS for ${fullHost} now -- A: ${a}; CNAME: ${cname}; SRV: ${srv}`);
}


// Who may point a name of ours where: anybody but an admin only at e4mc.
const FORWARD_OK = /(^|\.)e4mc\.link$/;

// The same cleaning subLabel does, but refusing rather than mangling: a name
// that had to be changed to be safe is not the name that was asked for.
function subLabelSafe(s) {
  const v = String(s || "").trim().toLowerCase();
  if (!v || v.length > 80) return null;
  return /^[a-z0-9]([a-z0-9-]*[a-z0-9])?(\.[a-z0-9]([a-z0-9-]*[a-z0-9])?)*$/.test(v) ? v : null;
}
function encodeFrame(type, streamId, payload) {
  const len = payload ? payload.length : 0;
  const buf = Buffer.allocUnsafe(9 + len);
  buf.writeUInt8(type, 0); buf.writeUInt32BE(streamId >>> 0, 1); buf.writeUInt32BE(len, 5);
  if (len) payload.copy(buf, 9);
  return buf;
}
function createDecoder(onFrame, onError) {
  let buf = Buffer.alloc(0);
  return (chunk) => {
    buf = buf.length ? Buffer.concat([buf, chunk]) : chunk;
    while (buf.length >= 9) {
      const len = buf.readUInt32BE(5);
      // A garbage length (e.g. an old/incompatible client, or something speaking
      // the wrong protocol at the control port) would otherwise buffer forever /
      // OOM. No legitimate control frame is anywhere near this big.
      if (len > 8 * 1024 * 1024) {
        // The first bytes go with it, so whoever logs this can say what it
        // was rather than just that it was wrong.
        if (onError) onError(Object.assign(new Error("oversized frame"), { head: Buffer.from(buf.subarray(0, 24)) }));
        return;
      }
      if (buf.length < 9 + len) break;
      try {
        const r = onFrame(buf.readUInt8(0), buf.readUInt32BE(1), Buffer.from(buf.subarray(9, 9 + len)));
        if (r && typeof r.then === "function") r.catch((e) => { if (onError) onError(e); });
      } catch (e) { if (onError) onError(e); return; }
      buf = buf.subarray(9 + len);
    }
  };
}

// ───────────────────────── Minecraft VarInt / handshake ─────────────────
function readVarInt(buf, offset) {
  let numRead = 0, result = 0, byte;
  do {
    if (offset + numRead >= buf.length) return null; // incomplete
    byte = buf[offset + numRead];
    result |= (byte & 0x7f) << (7 * numRead);
    numRead++;
    if (numRead > 5) throw new Error("VarInt too big");
  } while ((byte & 0x80) !== 0);
  return { value: result, size: numRead };
}
function writeVarInt(value) {
  const bytes = [];
  let v = value >>> 0;
  do { let b = v & 0x7f; v >>>= 7; if (v !== 0) b |= 0x80; bytes.push(b); } while (v !== 0);
  return Buffer.from(bytes);
}
function mcString(str) {
  const b = Buffer.from(str, "utf8");
  return Buffer.concat([writeVarInt(b.length), b]);
}
function mcPacket(id, payload) {
  const body = Buffer.concat([writeVarInt(id), payload]);
  return Buffer.concat([writeVarInt(body.length), body]);
}

// Parse the first (handshake) packet. Returns { address, nextState, consumed } or
// null if not enough bytes yet.
function parseHandshake(buf) {
  const lenVar = readVarInt(buf, 0);
  if (!lenVar) return null;
  const total = lenVar.size + lenVar.value;
  if (buf.length < total) return null;
  let off = lenVar.size;
  const pid = readVarInt(buf, off); off += pid.size;
  if (pid.value !== 0x00) return { unknown: true, consumed: total };
  const proto = readVarInt(buf, off); off += proto.size;
  const addrLen = readVarInt(buf, off); off += addrLen.size;
  const address = buf.toString("utf8", off, off + addrLen.value); off += addrLen.value;
  const port = buf.readUInt16BE(off);
  off += 2; // unsigned short port
  const nextState = readVarInt(buf, off); off += nextState.size;
  return { protocol: proto.value, address, port, nextState: nextState.value, consumed: total };
}

// Full hostname the client connected to (strips Forge's \0FML\0 handshake tag).
// Hosts are keyed by this so we can route multiple domains, not just the primary.
// And without a trailing dot, which a client that found the name through an
// SRV record keeps on it ("name.redstonemc.net.").
function hostFromAddress(address) {
  return (address || "").split("\0")[0].toLowerCase().trim().replace(/\.$/, "");
}

// ───────────────────────── offline placeholder ──────────────────────────
// Load the server-list favicon lazily + cache by mtime so you can drop in / swap
// the Velocity server-icon.png without restarting. Minecraft only accepts a
// 64×64 PNG data URI, so we validate the PNG signature.
let _iconCache = { mtime: 0, data: null };
function offlineIcon() {
  try {
    if (!fs.existsSync(OFFLINE_ICON)) return null;
    const st = fs.statSync(OFFLINE_ICON);
    if (st.mtimeMs !== _iconCache.mtime) {
      const buf = fs.readFileSync(OFFLINE_ICON);
      const isPng = buf.length > 8 && buf[0] === 0x89 && buf[1] === 0x50 && buf[2] === 0x4e && buf[3] === 0x47;
      _iconCache = { mtime: st.mtimeMs, data: isPng ? "data:image/png;base64," + buf.toString("base64") : null };
      if (!isPng) log("offline icon is not a PNG, ignoring:", OFFLINE_ICON);
    }
    return _iconCache.data;
  } catch { return null; }
}

function statusJson(kind) {
  // Mirrors the old Velocity MOTDs:
  //   <dark_red>This server doesn't exist<newline><red>redstone-launcher.com
  //   <dark_red>This server is offline<newline><red>redstone-launcher.com
  const line1 = kind === "offline" ? "This server is offline" : "This server doesn't exist";
  const description = {
    text: "", extra: [
      { text: line1, color: "dark_red" },
      { text: "\n" },
      { text: "redstone-launcher.com", color: "red" },
    ],
  };
  const obj = { version: { name: "Redstone Launcher", protocol: -1 }, players: { max: 0, online: 0, sample: [] }, description };
  const icon = offlineIcon();
  if (icon) obj.favicon = icon;
  return JSON.stringify(obj);
}

// Serve a status/login placeholder to a client whose subdomain isn't live.
function servePlaceholder(sock, handshake, kind) {
  if (handshake.nextState === 1) {
    // Wait for the Status Request, reply with Status Response, then echo Ping.
    const decode = createMcReader((id, payload) => {
      if (id === 0x00) sock.write(mcPacket(0x00, mcString(statusJson(kind))));
      else if (id === 0x01) sock.write(mcPacket(0x01, payload)); // pong echoes the long
    });
    sock.on("data", decode);
  } else {
    // Login: send a Disconnect with a chat message, then close.
    const msg = kind === "offline"
      ? { text: "This server is offline right now.", color: "red" }
      : { text: "This server doesn't exist.", color: "red" };
    sock.write(mcPacket(0x00, mcString(JSON.stringify(msg))));
    setTimeout(() => { try { sock.end(); } catch { /* ignore */ } }, 100);
  }
}

// A length-prefixed Minecraft packet reader (post-handshake, uncompressed).
function createMcReader(onPacket) {
  let buf = Buffer.alloc(0);
  return (chunk) => {
    buf = buf.length ? Buffer.concat([buf, chunk]) : chunk;
    for (;;) {
      const lv = readVarInt(buf, 0);
      if (!lv || buf.length < lv.size + lv.value) break;
      const body = buf.subarray(lv.size, lv.size + lv.value);
      const idv = readVarInt(body, 0);
      onPacket(idv.value, Buffer.from(body.subarray(idv.size)));
      buf = buf.subarray(lv.size + lv.value);
    }
  };
}

// ───────────────────────── state / admins ───────────────────────────────
function loadJson(file, fallback) { try { return JSON.parse(fs.readFileSync(file, "utf8")); } catch { return fallback; } }
let adminUuids = new Set((loadJson(ADMINS_FILE, { uuids: [] }).uuids || []).map(u => String(u).replace(/-/g, "").toLowerCase()));
// subdomain -> { last, uuid, name }. A file written before the owner was
// recorded holds a bare timestamp instead, which recentSubUsed reads too.
let recentSubs = loadJson(STATE_FILE, {});
function saveState() { try { fs.writeFileSync(STATE_FILE, JSON.stringify(recentSubs)); } catch { /* ignore */ } }
const recentSubEntry = (host) => {
  const v = recentSubs[host];
  if (v == null) return null;
  return typeof v === "object" ? v : { last: Number(v) || 0, uuid: null, name: null };
};
const recentSubUsed = (host) => { const e = recentSubEntry(host); return e ? e.last : 0; };
// A name given out as a DNS record (an e4mc alias) is remembered too, so a
// player who tries it after the share has ended is told it is offline rather
// than that it never existed.
function rememberName(host, who) {
  recentSubs[host] = { last: Date.now(), uuid: (who && who.uuid) || null, name: (who && who.name) || null };
  saveState();
}
// Offline rather than "doesn't exist": the name itself was used, or it sits
// under somebody's own name (x.<them>.redstonemc.net) that was.
function nameWasUsed(host) {
  if (Date.now() - recentSubUsed(host) < RECENT_MS) return true;
  const suffix = "." + DOMAIN;
  if (!host.endsWith(suffix)) return false;
  const labels = host.slice(0, -suffix.length).split(".");
  const owner = labels[labels.length - 1];
  if (!owner) return false;
  const ownerHost = owner + suffix;
  return Object.keys(recentSubs).some(h => (h === ownerHost || h.endsWith("." + ownerHost))
    && Date.now() - recentSubUsed(h) < RECENT_MS);
}

// ───────────────────────── Mojang hasJoined auth ────────────────────────
function hasJoined(username, serverId) {
  return new Promise((resolve) => {
    const url = `https://sessionserver.mojang.com/session/minecraft/hasJoined?username=${encodeURIComponent(username)}&serverId=${encodeURIComponent(serverId)}`;
    https.get(url, (res) => {
      if (res.statusCode !== 200) { res.resume(); return resolve(null); }
      let data = ""; res.on("data", c => data += c);
      res.on("end", () => { try { resolve(JSON.parse(data)); } catch { resolve(null); } });
    }).on("error", () => resolve(null));
  });
}

// full hostname -> { send, streams, nextStream }
const hosts = new Map();

// Non-admins may only claim <username>.DOMAIN or <label>.<username>.DOMAIN. The
// `username` here is the Mojang-VERIFIED profile name (never client-supplied).
function nonAdminSubAllowed(requested, username) {
  const u = username.toLowerCase();
  const labels = requested.split(".");
  return requested === u || (labels.length >= 2 && labels[labels.length - 1] === u);
}

// ───────────────────────── control server (TLS) ─────────────────────────
let tlsOptions;
try { tlsOptions = { key: fs.readFileSync(TLS_KEY), cert: fs.readFileSync(TLS_CERT) }; }
catch (e) {
  console.error(`\n[Redstone Relay] Could not read TLS cert.\n  key : ${TLS_KEY}\n  cert: ${TLS_CERT}\n  (${e.code || e.message})\n\nGet one with: sudo certbot certonly --standalone -d ${DOMAIN} -d '*.${DOMAIN}'\n`);
  process.exit(1);
}

// The certificate is re-read when it changes on disk.
//
// It used to be read once here and baked into a single secure context for the
// life of the process, which meant certbot's renewal never reached the running
// relay: it carried on presenting the expired chain, and every client kept
// refusing it with "certificate has expired" however many times they renewed
// or restarted their launcher. Only restarting the relay fixed it, which is
// not something a renewal does.
//
// Watched AND polled, because certbot does not rewrite these files -- it
// writes a new directory and moves the `live` symlink, which a watch on the
// path itself does not always see.
let certLoadedAt = 0;
let certStamp = "";
let secureContext = tls.createSecureContext(tlsOptions);
const CERT_RECHECK_MS = 60 * 1000;

const certFingerprint = () => {
  try {
    const a = fs.statSync(TLS_CERT), b = fs.statSync(TLS_KEY);
    return `${a.mtimeMs}:${a.size}:${b.mtimeMs}:${b.size}`;
  } catch { return certStamp; }         // unreadable for a moment: keep what works
};
certStamp = certFingerprint();

// `now` only skips the once-a-minute throttle (the watch and the poll have
// already decided it is worth a look). Whether anything is actually re-read is
// always down to the fingerprint -- it used to be skipped for a forced check,
// so the minute poll rebuilt the context and logged a line every single minute
// for the life of the process, which buried every other log the relay wrote.
function reloadCertIfChanged(now_ = false) {
  const now = Date.now();
  if (!now_ && now - certLoadedAt < CERT_RECHECK_MS) return;
  certLoadedAt = now;
  const stamp = certFingerprint();
  if (stamp === certStamp) return;
  try {
    const next = { key: fs.readFileSync(TLS_KEY), cert: fs.readFileSync(TLS_CERT) };
    secureContext = tls.createSecureContext(next);
    tlsOptions = next;
    certStamp = stamp;
    console.log(`[Redstone Relay] Reloaded the TLS certificate${certExpiry() ? `, good until ${certExpiry()}` : ""}.`);
  } catch (e) {
    // A half-written file during a renewal: keep serving the old context and
    // try again on the next connection rather than dropping TLS entirely.
    console.error(`[Redstone Relay] Could not reload the TLS certificate (${e.code || e.message}); keeping the one in use.`);
  }
}

// When the certificate in use runs out, so the log says so before clients do.
function certExpiry() {
  try {
    const pem = String(tlsOptions.cert);
    const der = Buffer.from(pem.split("-----")[2].replace(/\s+/g, ""), "base64");
    const x = new crypto.X509Certificate(der);
    return x.validTo;
  } catch { return ""; }
}

try {
  // The directory, not the file: a moved symlink shows up as a change here.
  // A renewal writes several files, so the watch fires in a burst -- settle
  // first, then look once.
  let settle = null;
  fs.watch(path.dirname(TLS_CERT), { persistent: false }, () => {
    if (settle) return;
    settle = setTimeout(() => { settle = null; reloadCertIfChanged(true); }, 1000);
    settle.unref?.();
  });
} catch { /* no watch available: the poll below still covers it */ }
setInterval(() => reloadCertIfChanged(true), CERT_RECHECK_MS).unref();
// ── Per-account storage ─────────────────────────────────────────────────────
// A place for a signed-in account to keep things that should follow it between
// computers — its skin library, to begin with. Keyed by the Mojang UUID that
// hasJoined verified on THIS connection, so an account can only ever read and
// write its own blob; nothing the client claims about its identity is used.
const SYNC_DIR = process.env.RELAY_SYNC_DIR || path.join(__dirname, "sync");
const SYNC_MAX_BYTES = parseInt(process.env.RELAY_SYNC_MAX || String(4 * 1024 * 1024), 10);
const SYNC_KINDS = new Set(["skins"]);

// The UUID comes from Mojang's sessionserver so it is always 32 hex
// characters, but it ends up in a filename — check it rather than trust it.
const syncPath = (uuid, kind) => {
  const id = String(uuid || "").toLowerCase();
  if (!/^[0-9a-f]{32}$/.test(id)) throw new Error("bad account id");
  if (!SYNC_KINDS.has(kind)) throw new Error("bad sync kind");
  return path.join(SYNC_DIR, `${id}.${kind}.json`);
};

function syncRead(uuid, kind) {
  try { return JSON.parse(fs.readFileSync(syncPath(uuid, kind), "utf8")); }
  catch { return null; }
}

function syncWrite(uuid, kind, value) {
  const body = JSON.stringify(value);
  if (Buffer.byteLength(body) > SYNC_MAX_BYTES) {
    throw new Error(`Too large (limit ${Math.round(SYNC_MAX_BYTES / 1024)} KB)`);
  }
  fs.mkdirSync(SYNC_DIR, { recursive: true });
  // Write-then-rename, so a crash mid-write can't leave a truncated library.
  const tmp = syncPath(uuid, kind) + ".tmp";
  fs.writeFileSync(tmp, body);
  fs.renameSync(tmp, syncPath(uuid, kind));
}

// ───────────────────────── who has used the launcher ────────────────────
// The friends panel shows, on a player's details, whether they have used
// Redstone Launcher and when they last did. That can only be answered here:
// the launcher on one computer has no way of knowing about anybody else.
//
// Only what is needed to answer it is kept — the account's UUID, the first and
// last time it was seen, and the name it had, so a details page can be filled
// in for a player who is not a friend yet. It is written ONLY from a UUID that
// Mojang's hasJoined verified on this connection, so nobody can mark anybody
// else as a user, and read back by UUID only, which is already public.
const SEEN_FILE = process.env.RELAY_SEEN || path.join(__dirname, "relay-seen.json");
const SEEN_QUERY_MAX = 50;
let seenUsers = loadJson(SEEN_FILE, {});
let seenDirty = false;
// Batched: a busy relay would otherwise rewrite the whole file on every
// connection.
setInterval(() => {
  if (!seenDirty) return;
  seenDirty = false;
  try { fs.writeFileSync(SEEN_FILE, JSON.stringify(seenUsers)); } catch { /* ignore */ }
}, 30_000).unref();

function markSeen(uuid, name) {
  const id = String(uuid || "").toLowerCase();
  if (!/^[0-9a-f]{32}$/.test(id)) return;
  const now = Date.now();
  const was = seenUsers[id];
  seenUsers[id] = { first: (was && was.first) || now, last: now, name: name || (was && was.name) || null };
  seenDirty = true;
}

function lookupSeen(ids) {
  const out = {};
  for (const raw of (Array.isArray(ids) ? ids : []).slice(0, SEEN_QUERY_MAX)) {
    const id = String(raw || "").replace(/-/g, "").toLowerCase();
    if (!/^[0-9a-f]{32}$/.test(id)) continue;
    const hit = seenUsers[id];
    out[id] = hit ? { first: hit.first, last: hit.last, name: hit.name || null } : null;
  }
  return out;
}

// ───────────────────────── suggestions ──────────────────────────────────
// What people would like the launcher to do. Submitting needs a premium
// account, which this connection has already proved with hasJoined, so a
// suggestion always has a real person behind it and the same person can be
// told what happened to it.
//
// Reading them all, and acting on them, is the admin panel's job — see the
// section below this one.
const SUGGEST_FILE = process.env.RELAY_SUGGESTIONS || path.join(__dirname, "relay-suggestions.json");
const SUGGEST_MAX_TITLE = 120;
const SUGGEST_MAX_BODY = 4000;
const SUGGEST_PER_DAY = 5;
// Accounts are linked by where they connected from, so that timing somebody
// out is not undone by signing in with an alt. The address itself is never
// stored — only a salted hash of it, which is enough to tell "these two
// accounts came from the same place" and nothing else. The salt is generated
// once and kept with the data, so the hashes are useless anywhere else.
const HOSTS_PER_ACCOUNT = 6;

let suggestions = loadJson(SUGGEST_FILE, null) || { salt: crypto.randomBytes(16).toString("hex"), items: [], timeouts: {}, hosts: {} };
if (!suggestions.salt) suggestions.salt = crypto.randomBytes(16).toString("hex");
suggestions.items ||= []; suggestions.timeouts ||= {}; suggestions.hosts ||= {};
let suggestDirty = false;
setInterval(() => {
  if (!suggestDirty) return;
  suggestDirty = false;
  try { fs.writeFileSync(SUGGEST_FILE, JSON.stringify(suggestions)); } catch { /* ignore */ }
}, 15_000).unref();
const saveSuggestions = () => { suggestDirty = true; };

const hostTag = (addr) => crypto.createHash("sha256")
  .update(suggestions.salt + "|" + String(addr || "")).digest("hex").slice(0, 24);

function noteHost(uuid, addr) {
  if (!addr) return;
  const tag = hostTag(addr);
  const list = suggestions.hosts[uuid] || [];
  if (!list.includes(tag)) {
    list.unshift(tag);
    suggestions.hosts[uuid] = list.slice(0, HOSTS_PER_ACCOUNT);
    saveSuggestions();
  }
}

// Every account that has connected from anywhere this one has.
function linkedAccounts(uuid) {
  const mine = new Set(suggestions.hosts[uuid] || []);
  const out = new Set([uuid]);
  if (!mine.size) return [...out];
  for (const [other, tags] of Object.entries(suggestions.hosts)) {
    if (tags.some(t => mine.has(t))) out.add(other);
  }
  return [...out];
}

const timedOutUntil = (uuid) => {
  const until = suggestions.timeouts[uuid] || 0;
  return until > Date.now() ? until : 0;
};

const publicSuggestion = (s) => ({
  id: s.id, title: s.title, body: s.body, at: s.at,
  status: s.status, reason: s.reason || null, decidedAt: s.decidedAt || null,
});
// Everything the admin panel draws about one suggestion, including the things
// it would otherwise have to work out for itself: the panel is a renderer and
// nothing more, so a row carries no loose ends.
const adminSuggestion = (s) => ({
  ...publicSuggestion(s), uuid: s.uuid, name: s.name,
  who: s.name || s.uuid, timedOut: timedOutUntil(s.uuid) || null,
});

// ───────────────────────── Signing a shared theme ────────────────────────
//
// A theme can be exported and passed around, and it names the person who
// made it. Anybody can edit a JSON file, so the name on its own means
// nothing: it has to be impossible to take someone else's theme, put your own
// name on it, and still have it check out — and equally impossible to keep
// their name on something you changed.
//
// So the relay signs it. It is the only party here that knows who anybody is:
// the connection has already proved its Minecraft account with Mojang's
// hasJoined, so the author is taken from the CONNECTION and never from the
// request. The signature covers the author and the theme's hash together,
// which is what fuses the two: change either and it stops verifying.
//
// The key pair is the relay's, made once and kept here. Only the public half
// ever leaves, and a launcher fetches that over the same verified TLS it uses
// for everything else, then remembers it.
const THEME_KEY_FILE = process.env.RELAY_THEME_KEY || path.join(__dirname, "relay-theme-key.json");
let themeKeys = null;
function themeKeyPair() {
  if (themeKeys) return themeKeys;
  try {
    const saved = JSON.parse(fs.readFileSync(THEME_KEY_FILE, "utf8"));
    themeKeys = {
      privateKey: crypto.createPrivateKey(saved.privateKey),
      publicKeyPem: saved.publicKey,
    };
    return themeKeys;
  } catch { /* none yet */ }
  const { privateKey, publicKey } = crypto.generateKeyPairSync("ed25519");
  const privatePem = privateKey.export({ type: "pkcs8", format: "pem" });
  const publicPem = publicKey.export({ type: "spki", format: "pem" });
  try {
    fs.writeFileSync(THEME_KEY_FILE, JSON.stringify({ privateKey: privatePem, publicKey: publicPem }, null, 2), { mode: 0o600 });
  } catch (e) { log(`theme key could not be saved: ${e.message}`); }
  themeKeys = { privateKey, publicKeyPem: publicPem };
  return themeKeys;
}

function handleTheme(req, who) {
  const op = String((req && req.op) || "");
  if (op === "key") {
    return { ok: true, publicKey: themeKeyPair().publicKeyPem, algorithm: "ed25519" };
  }
  if (op === "sign") {
    const hash = String((req && req.hash) || "");
    // A sha-256 of the theme and nothing else: the relay never sees or stores
    // the theme itself, only the fingerprint it is asked to vouch for.
    if (!/^[0-9a-f]{64}$/.test(hash)) return { ok: false, error: "A theme hash is required" };
    if (!who || !who.uuid || !who.name) return { ok: false, error: "Sign in with a Minecraft account first" };
    const { privateKey, publicKeyPem } = themeKeyPair();
    // The exact bytes a launcher will rebuild to verify. Fixed order, one
    // separator that cannot appear in any of the three fields.
    const message = Buffer.from(`redstone-theme:v1\n${who.uuid}\n${who.name}\n${hash}`, "utf8");
    const signature = crypto.sign(null, message, privateKey).toString("base64");
    return {
      ok: true,
      author: { uuid: who.uuid, name: who.name },
      hash, signature, algorithm: "ed25519", version: 1,
      publicKey: publicKeyPem,
    };
  }
  return { ok: false, error: `Unknown theme op: ${op}` };
}

function handleSuggest(req, who) {
  const op = String(req.op || "");

  if (op === "submit") {
    const until = timedOutUntil(who.uuid);
    if (until) return { ok: false, error: "timed out", until };
    const title = String(req.title || "").trim().slice(0, SUGGEST_MAX_TITLE);
    const body = String(req.body || "").trim().slice(0, SUGGEST_MAX_BODY);
    if (title.length < 4) return { ok: false, error: "Give it a title." };
    if (body.length < 20) return { ok: false, error: "Say a bit more about it." };
    const dayAgo = Date.now() - 86400000;
    const recent = suggestions.items.filter(s => s.uuid === who.uuid && s.at > dayAgo).length;
    if (recent >= SUGGEST_PER_DAY) return { ok: false, error: `That is ${SUGGEST_PER_DAY} today. Try again tomorrow.` };
    const item = {
      id: crypto.randomBytes(8).toString("hex"),
      uuid: who.uuid, name: who.name || null,
      title, body, at: Date.now(), status: "pending", reason: null,
    };
    suggestions.items.push(item);
    saveSuggestions();
    log("suggestion", item.id, "from", who.name || who.uuid);
    return { ok: true, suggestion: publicSuggestion(item) };
  }

  if (op === "mine") {
    const mine = suggestions.items.filter(s => s.uuid === who.uuid)
      .sort((a, b) => b.at - a.at).map(publicSuggestion);
    return { ok: true, suggestions: mine, timedOutUntil: timedOutUntil(who.uuid) || null };
  }

  return { ok: false, error: "unknown op" };
}

// ───────────────────────── the admin panel ──────────────────────────────
// Typing viewAdmin("…") into the launcher's devtools opens a window that is
// nothing but a renderer: it asks here what panels exist and draws whatever
// comes back. None of the layout lives in the launcher, so a second panel is
// added in this file and only in this file — no launcher release needed, and
// an old launcher gets the new panel the moment the relay restarts.
//
// A panel describes itself:
//   id, title            the sidebar entry
//   empty                what to say when there are no rows
//   list                 { op }        where the rows come from
//   key                  the row field that identifies a row
//   search               row fields a typed search looks through
//   filters              { field, empty, options: [{ value, label }] }
//   row                  { head, sub, title, badge }    the left column
//   detail               an ordered list of blocks for the right pane
//
// Blocks: heading, meta, text, note, form. Anything a block names is a field
// of a row — the rows arrive flat and complete, so the renderer never has to
// know what a suggestion is.
//
// The password lives in a file beside this script that is NOT in the
// repository — see admin-password.txt in the README. It is compared in
// constant time against its own hash, so a wrong guess takes exactly as long
// as a right one, and it is re-read every minute so it can be changed on a
// relay that is already running.
// It lives in config.json now, which config.js moved it into on the first
// run that found an admin-password.txt -- so a box that has not been touched
// comes up working and nobody has to be told to do anything. Still the hash
// and never the password, still compared in constant time, and still re-read
// when it changes so it can be set on a relay that is already running.
const adminOk = (password) => config.adminPasswordOk(password);

const SUGGESTIONS_PANEL = {
  id: "suggestions",
  title: "Suggestions",
  empty: "Nobody has suggested anything yet.",
  list: { op: "suggestions.list" },
  key: "id",
  search: ["title", "body", "who"],
  filters: {
    field: "status", empty: "pending",
    options: [
      { value: "", label: "All" },
      { value: "pending", label: "Pending" },
      { value: "accepted", label: "Accepted" },
      { value: "denied", label: "Denied" },
    ],
  },
  row: {
    head: { uuid: "uuid", name: "name" },
    sub: "who", title: "title",
    badge: { field: "status", empty: "pending", tone: { accepted: "good", denied: "bad" } },
  },
  detail: [
    { kind: "heading", field: "title" },
    {
      kind: "meta", head: { uuid: "uuid", name: "name" },
      parts: [
        { field: "who" },
        { field: "at", as: "date" },
        { field: "status", empty: "pending" },
        { field: "timedOut", as: "date", prefix: "timed out until " },
      ],
    },
    { kind: "text", field: "body" },
    { kind: "note", field: "reason", label: "Reason given" },
    {
      kind: "form",
      inputs: [{ id: "reason", placeholder: "Reason (shown to them)", from: "reason", grow: true }],
      actions: [
        { label: "Accept", op: "suggestions.act", args: { action: "accept" }, send: { id: "id" }, with: ["reason"] },
        { label: "Deny", tone: "bad", op: "suggestions.act", args: { action: "deny" }, send: { id: "id" }, with: ["reason"] },
        { label: "Reopen", op: "suggestions.act", args: { action: "pending" }, send: { id: "id" }, with: ["reason"] },
      ],
    },
    {
      kind: "form", label: "The submitter:",
      inputs: [{ id: "days", placeholder: "Days", value: "7", width: 90, number: true }],
      actions: [
        {
          label: "Time out", tone: "bad", op: "suggestions.timeout", send: { uuid: "uuid" }, with: ["days"],
          confirm: {
            text: "Stop {who} — and every account that has connected from the same place — "
              + "from sending suggestions for {days#day}?",
            ok: "Time out", danger: true,
          },
          refresh: true,
        },
        { label: "Lift", op: "suggestions.timeout", args: { days: 0 }, send: { uuid: "uuid" }, refresh: true },
      ],
    },
  ],
};

// ── Who has used the launcher ───────────────────────────────────────────────
//
// Everything the relay knows about an account, which is: a name, when it was
// first seen and when it was last seen, whether it is timed out, and how many
// other accounts have connected from somewhere it has. Nothing is collected
// for this -- it is the `seen` record the friends list already reads, shown
// whole.
const USERS_PANEL = {
  id: "users",
  title: "Users",
  empty: "Nobody has used the launcher yet.",
  list: { op: "users.list" },
  key: "uuid",
  search: ["name", "uuid"],
  filters: {
    field: "when", empty: "older",
    options: [
      { value: "", label: "All" },
      { value: "today", label: "Today" },
      { value: "week", label: "This week" },
      { value: "month", label: "This month" },
      { value: "older", label: "Older" },
    ],
  },
  row: {
    head: { uuid: "uuid", name: "name" },
    title: "name", sub: "lastText",
    badge: { field: "state", empty: "ok", tone: { admin: "good", "timed out": "bad" } },
  },
  detail: [
    // The player as the friend-info modal shows one: a render you can turn,
    // not a 34-pixel head.
    { kind: "player", head: { uuid: "uuid", name: "name" } },
    { kind: "heading", field: "name" },
    {
      kind: "meta", head: { uuid: "uuid", name: "name" },
      parts: [
        { field: "uuid" },
        { field: "first", as: "date", prefix: "first seen " },
        { field: "last", as: "date", prefix: "last seen " },
        { field: "state", empty: "ok" },
        { field: "timedOut", as: "date", prefix: "timed out until " },
      ],
    },
    { kind: "note", field: "linkedText", label: "Accounts sharing a connection" },
    { kind: "note", field: "addressText", label: "Relay addresses" },
    {
      kind: "form", label: "Suggestions:",
      inputs: [{ id: "days", placeholder: "Days", value: "7", width: 90, number: true }],
      actions: [
        {
          label: "Time out", tone: "bad", op: "suggestions.timeout", send: { uuid: "uuid" }, with: ["days"],
          confirm: {
            text: "Stop {name} — and every account that has connected from the same place — "
              + "from sending suggestions for {days#day}?",
            ok: "Time out", danger: true,
          },
          refresh: true,
        },
        { label: "Lift", op: "suggestions.timeout", args: { days: 0 }, send: { uuid: "uuid" }, refresh: true },
      ],
    },
  ],
};

// ── What is being relayed ───────────────────────────────────────────────────
//
// Every address the relay has registered: whose it is, when it was last used,
// and whether it is up this second. The live ones come from the connection
// table and the rest from the file that outlives a restart.
const RELAY_PANEL = {
  id: "relay",
  title: "Relay",
  empty: "No address has ever been registered.",
  list: { op: "relay.list" },
  key: "host",
  search: ["host", "name", "uuid"],
  filters: {
    field: "state", empty: "offline",
    options: [
      { value: "", label: "All" },
      { value: "up", label: "Up now" },
      { value: "offline", label: "Offline" },
    ],
  },
  row: {
    head: { uuid: "uuid", name: "name" },
    title: "host", sub: "lastText",
    badge: { field: "state", empty: "offline", tone: { up: "good" } },
  },
  detail: [
    { kind: "heading", field: "host" },
    {
      kind: "meta", head: { uuid: "uuid", name: "name" },
      parts: [
        { field: "name", empty: "owner unknown" },
        { field: "state", empty: "offline" },
        { field: "since", as: "date", prefix: "up since " },
        { field: "last", as: "date", prefix: "last used " },
        { field: "streams", prefix: "players: " },
        { field: "port", prefix: "their port " },
      ],
    },
    { kind: "note", field: "packText", label: "Resource pack" },
    {
      kind: "form", label: "This address:",
      actions: [
        {
          label: "Disconnect", tone: "bad", op: "relay.drop", send: { host: "host" },
          confirm: { text: "Drop {host}? Anybody playing on it is thrown off.", ok: "Disconnect", danger: true },
          refresh: true,
        },
        {
          label: "Forget", op: "relay.forget", send: { host: "host" },
          confirm: { text: "Forget {host}? It stops being offered as recently used.", ok: "Forget" },
          refresh: true,
        },
      ],
    },
  ],
};

// ── The relay's own settings ──────────────────────────────────────────────
//
// The credentials and the deployment settings, editable from the panel
// instead of over SSH. It is NOT behind the admin password: the password is
// shared with whoever helps run the relay, and this page changes the relay's
// own credentials, which is not the same trust. It is behind the account,
// verified by Mojang's hasJoined on this connection -- so being on the
// owner list and being signed in as that account are both required, and
// neither can be claimed by a modified client.
//
// Anybody else does not see the panel at all (see panelsFor), and the ops
// refuse them even if they ask for them by name.
const SETTINGS_PANEL = {
  id: "settings",
  title: "Relay settings",
  empty: "Nothing to configure.",
  list: { op: "settings.list" },
  key: "id",
  search: ["label"],
  row: {
    title: "label",
    sub: "state",
    badge: { field: "source", tone: { environment: "bad", file: "good" } },
  },
  detail: [
    { kind: "heading", field: "label" },
    { kind: "note", field: "help" },
    { kind: "note", field: "state", label: "Now" },
    { kind: "note", field: "note", label: "Where it comes from" },
    {
      // `inputs` and `with`, as every other form here: the panel draws
      // `inputs` and sends what was typed in them through an action's
      // `with`. This one was written with `fields`, which nothing reads, so
      // it showed Save and Clear with nowhere to type -- and Save sent the
      // row's own "value" (there is none) rather than anything typed.
      kind: "form", label: "Change it:",
      inputs: [{ id: "value", placeholder: "New value", grow: true, from: "current", secretIf: "secret" }],
      actions: [
        {
          label: "Save", tone: "good", op: "settings.set",
          send: { id: "id" }, with: ["value"],
          refresh: true,
        },
        {
          label: "Clear", op: "settings.clear", send: { id: "id" },
          confirm: { text: "Clear {label}? It goes back to its default.", ok: "Clear" },
          refresh: true,
        },
      ],
    },
  ],
};

const ADMIN_PANELS = [SUGGESTIONS_PANEL, USERS_PANEL, RELAY_PANEL];
/**
 * Which panels this account gets.
 *
 * The settings panel is only offered to the people who may use it, so it is
 * not a locked door on everybody else's screen.
 */
const panelsFor = (who) =>
  config.isOwner(who && who.uuid) ? [...ADMIN_PANELS, SETTINGS_PANEL] : ADMIN_PANELS;

/** One setting as a row of the panel. */
function settingRow(f) {
  const where = {
    environment: `Set by ${f.env} on the service, which overrides this page.`,
    file: `Set in ${path.basename(config.FILE)}.`,
    default: "Not set; the built-in default is in use.",
  }[f.source];
  const secret = f.set !== undefined;
  return {
    id: f.id, label: f.label, help: f.help, source: f.source, note: where,
    // Whether the box is a password box, and what it starts with: the
    // current value for an ordinary setting, nothing ever for a secret.
    secret,
    current: secret ? "" : (Array.isArray(f.value) ? f.value.join(", ") : String(f.value == null ? "" : f.value)),
    // Never the value of a secret. The panel shows that there IS one.
    state: f.set !== undefined
      ? (f.set ? "Set" : "Not set")
      : (Array.isArray(f.value) ? (f.value.join(", ") || "Not set") : (String(f.value || "") || "Not set")),
  };
}


// Which ops may only be used by an owner. Checked in handleAdmin against the
// account Mojang verified, not against anything the request says.
const OWNER_OPS = new Set(["settings.list", "settings.set", "settings.clear"]);

const ADMIN_OPS = {
  "settings.list": () => ({ ok: true, rows: config.describe().map(settingRow) }),

  "settings.set": (req) => {
    const id = String(req.id || "");
    const value = req.value == null ? "" : String(req.value);
    if (!value.trim()) return { ok: false, error: "Nothing to save." };
    try {
      config.set({ [id]: value });
      // Never the value, and never which setting on a secret -- the log is
      // the one place a password would otherwise end up written down.
      log("admin settings.set", id);
      return { ok: true };
    } catch (e) { return { ok: false, error: String(e && e.message || e) }; }
  },

  "settings.clear": (req) => {
    try {
      config.set({ [String(req.id || "")]: "" });
      log("admin settings.clear", String(req.id || ""));
      return { ok: true };
    } catch (e) { return { ok: false, error: String(e && e.message || e) }; }
  },

  "suggestions.list": () => ({
    ok: true,
    rows: suggestions.items.slice().sort((a, b) => b.at - a.at).map(adminSuggestion),
  }),

  "suggestions.act": (req) => {
    const item = suggestions.items.find(s => s.id === String(req.id || ""));
    if (!item) return { ok: false, error: "no such suggestion" };
    const action = String(req.action || "");
    if (!["accept", "deny", "pending"].includes(action)) return { ok: false, error: "bad action" };
    item.status = action === "pending" ? "pending" : (action === "accept" ? "accepted" : "denied");
    item.reason = String(req.reason || "").trim().slice(0, 500) || null;
    item.decidedAt = Date.now();
    saveSuggestions();
    return { ok: true, row: adminSuggestion(item) };
  },

  "users.list": () => {
    const now = Date.now();
    const band = (ms) => {
      const age = now - Number(ms || 0);
      if (age < 86400000) return "today";
      if (age < 7 * 86400000) return "week";
      if (age < 30 * 86400000) return "month";
      return "older";
    };
    const ago = (ms) => {
      const n = Number(ms || 0);
      if (!n) return "never";
      const mins = Math.floor((now - n) / 60000);
      if (mins < 1) return "just now";
      if (mins < 60) return `${mins} minute${mins === 1 ? "" : "s"} ago`;
      const hours = Math.floor(mins / 60);
      if (hours < 24) return `${hours} hour${hours === 1 ? "" : "s"} ago`;
      const days = Math.floor(hours / 24);
      return `${days} day${days === 1 ? "" : "s"} ago`;
    };
    // Which addresses belong to each account, so a user's entry can say.
    const byOwner = new Map();
    const add = (uuid, host) => {
      if (!uuid) return;
      const list = byOwner.get(uuid) || [];
      if (!list.includes(host)) list.push(host);
      byOwner.set(uuid, list);
    };
    for (const [host, h] of hosts) add(h.uuid, host);
    for (const host of Object.keys(recentSubs)) { const e = recentSubEntry(host); if (e) add(e.uuid, host); }

    const rows = Object.entries(seenUsers).map(([uuid, u]) => {
      const until = timedOutUntil(uuid);
      const linked = linkedAccounts(uuid).filter(x => x !== uuid);
      const mine = byOwner.get(uuid) || [];
      return {
        uuid, name: u.name || null,
        first: u.first || null, last: u.last || null,
        lastText: `last seen ${ago(u.last)}`,
        when: band(u.last),
        state: adminUuids.has(uuid) ? "admin" : (until ? "timed out" : "ok"),
        timedOut: until || null,
        linkedText: linked.length
          ? `${linked.length} other account${linked.length === 1 ? "" : "s"} has connected from somewhere this one has`
          : null,
        addressText: mine.length ? mine.join(", ") : null,
      };
    });
    rows.sort((a, b) => (b.last || 0) - (a.last || 0));
    return { ok: true, rows };
  },

  "relay.list": () => {
    const now = Date.now();
    const rows = [];
    const seenHosts = new Set();
    for (const [host, h] of hosts) {
      seenHosts.add(host);
      const e = recentSubEntry(host);
      rows.push({
        host, uuid: h.uuid || (e && e.uuid) || null, name: h.name || (e && e.name) || null,
        state: "up", since: h.at || null, last: (e && e.last) || h.at || null,
        lastText: "up now",
        streams: h.streams ? h.streams.size : 0,
        port: h.port || null,
        packText: packRoutes.has(host) ? "hosted here" : null,
      });
    }
    for (const host of Object.keys(recentSubs)) {
      if (seenHosts.has(host)) continue;
      const e = recentSubEntry(host);
      const days = e && e.last ? Math.floor((now - e.last) / 86400000) : null;
      rows.push({
        host, uuid: (e && e.uuid) || null, name: (e && e.name) || null,
        state: "offline", since: null, last: (e && e.last) || null,
        lastText: days == null ? "never used" : (days === 0 ? "used today" : `used ${days} day${days === 1 ? "" : "s"} ago`),
        streams: 0, port: null,
        packText: packRoutes.has(host) ? "hosted here" : null,
      });
    }
    // Up first, then by when it was last used.
    rows.sort((a, b) => (a.state === b.state ? (b.last || 0) - (a.last || 0) : a.state === "up" ? -1 : 1));
    return { ok: true, rows };
  },

  "relay.drop": (req) => {
    const host = String(req.host || "").toLowerCase();
    const h = hosts.get(host);
    if (!h) return { ok: false, error: "that address is not up" };
    hosts.delete(host);
    // Everybody playing through it is let go, rather than left on a stream
    // the relay no longer has a route for.
    try { for (const id of [...(h.streams ? h.streams.keys() : [])]) h.send(T.CLOSE, id, null); } catch { /* going anyway */ }
    log("admin dropped", host);
    return { ok: true, refresh: true, message: `${host} was disconnected.` };
  },

  "relay.forget": (req) => {
    const host = String(req.host || "").toLowerCase();
    if (!(host in recentSubs)) return { ok: false, error: "nothing is remembered about that address" };
    delete recentSubs[host];
    saveState();
    return { ok: true, refresh: true, message: `${host} was forgotten.` };
  },

  "suggestions.timeout": (req) => {
    const target = String(req.uuid || "").replace(/-/g, "").toLowerCase();
    if (!/^[0-9a-f]{32}$/.test(target)) return { ok: false, error: "bad account" };
    const days = Math.max(0, Math.min(3650, Number(req.days) || 0));
    const until = days ? Date.now() + days * 86400000 : 0;
    // The submitter AND every account that has connected from the same place,
    // so an alt does not walk straight round it.
    const all = linkedAccounts(target);
    for (const u of all) {
      if (until) suggestions.timeouts[u] = until; else delete suggestions.timeouts[u];
    }
    saveSuggestions();
    log("suggestion timeout", days ? `${days}d` : "lifted", "for", all.length, "account(s)");
    return {
      ok: true, refresh: true,
      message: days
        ? `Timed out ${all.length} account${all.length === 1 ? "" : "s"} for ${days} day${days === 1 ? "" : "s"}.`
        : `Lifted the timeout on ${all.length} account${all.length === 1 ? "" : "s"}.`,
    };
  },
};


// ── Cloud syncing ───────────────────────────────────────────────────────────
//
// The launcher can keep its settings, themes, instances and worlds in the
// user's own Google Drive. Two things it needs from here, and neither of them
// is the data: the relay never sees any of it.
//
//   The Google OAuth client. Making one is the relay owner's job, and it does
//   not belong in the repository, so it lives in config.json and is handed
//   out here. (A desktop OAuth client's "secret" is not really one -- every
//   copy of every installed app carries it -- but keeping it here means it
//   can be rotated without a release, and is not sitting in git.)
//
//   Half of the key the account data is encrypted with. The other half lives
//   in the user's Drive. Neither half alone opens anything: somebody who
//   gets at the Drive file still needs this relay to hand them the other
//   half, and it only does that for a connection that has proved that exact
//   Minecraft account with Mojang; and somebody who gets at this relay has
//   no Drive to take the first half from.
//
// This half is DERIVED rather than stored -- HMAC of the account's UUID under
// a key the relay keeps -- so there is no per-account table to lose, and
// losing the relay key is the only thing that invalidates anybody's.
function cloudRelayKey() {
  let hex = config.get("cloudKey");
  if (!/^[0-9a-f]{64}$/i.test(String(hex || ""))) {
    // Made once, on the first account that asks for it.
    hex = crypto.randomBytes(32).toString("hex");
    config.set({ cloudKey: hex });
    log("cloud: made this relay's key half");
  }
  return Buffer.from(String(hex), "hex");
}

// The key half for synced accounts, for whoever is signed in to this Google
// account with this launcher.
//
// It used to be tied to the Minecraft account, which meant a fresh computer
// signed in to the same Google Drive -- and to nothing else yet -- could not
// open the accounts it had synced. Now the launcher shows an ID token: Google's
// signed word on which account signed in, and to which app. Google is asked
// whether it is genuine, and only one issued to THIS relay's Google client
// counts, so a token from some other app cannot be brought here to ask for
// somebody's half. An ID token opens nothing -- it is not the access token
// that reaches the Drive -- so the relay still never holds a way to the other
// half. The answer is derived from the account's permanent id ("sub"), as the
// Minecraft one was from the UUID: nothing is stored per account.
async function googleKeyHalf(idToken) {
  const tok = String(idToken || "");
  if (!tok || tok.length > 8192) return { ok: false, error: "no Google sign-in" };
  const clientId = config.get("googleClientId");
  if (!clientId) return { ok: false, error: "This relay has no Google client set up yet." };
  let info = null;
  try {
    const r = await fetch("https://oauth2.googleapis.com/tokeninfo?id_token=" + encodeURIComponent(tok),
      { signal: AbortSignal.timeout(10000) });
    if (!r.ok) return { ok: false, error: "Google did not accept that sign-in" };
    info = await r.json();
  } catch { return { ok: false, error: "Google could not be asked about that sign-in" }; }
  const iss = info && String(info.iss || "");
  if (!info || info.aud !== clientId || !(iss === "accounts.google.com" || iss === "https://accounts.google.com")) {
    return { ok: false, error: "That sign-in was not made with this launcher" };
  }
  if (!(Number(info.exp) * 1000 > Date.now())) return { ok: false, error: "That sign-in has run out" };
  const sub = String(info.sub || "");
  if (!/^\d{5,40}$/.test(sub)) return { ok: false, error: "Google did not say whose sign-in it is" };
  const half = crypto.createHmac("sha256", cloudRelayKey())
    .update("cloud-sync-google-v1:" + sub).digest("hex");
  return { ok: true, half };
}

function handleCloud(req, who) {
  const op = String(req.op || "");
  if (op === "config") {
    const clientId = config.get("googleClientId");
    if (!clientId) {
      return { ok: false, error: "This relay has no Google client set up yet." };
    }
    return {
      ok: true,
      clientId,
      clientSecret: config.get("googleClientSecret") || "",
    };
  }
  if (op === "secret") {
    // Only ever for the account on this connection. `who.uuid` came from
    // Mojang's hasJoined for a serverId this relay made up a moment ago, so
    // asking for somebody else's is not a thing that can be expressed.
    const uuid = String(who && who.uuid || "");
    if (!/^[0-9a-f]{32}$/.test(uuid)) return { ok: false, error: "no account" };
    const half = crypto.createHmac("sha256", cloudRelayKey())
      .update("cloud-sync-v1:" + uuid).digest("hex");
    return { ok: true, half };
  }
  return { ok: false, error: "unknown op" };
}

function handleAdmin(req, who) {
  if (!adminOk(req.password)) return { ok: false, error: "no" };
  const op = String(req.op || "");
  if (op === "panels") return { ok: true, panels: panelsFor(who) };
  const fn = ADMIN_OPS[op];
  if (!fn) return { ok: false, error: "unknown op" };
  // The settings are the relay's own credentials, so the password is not
  // enough for them: the account has to be on the owner list, and `who` came
  // from Mojang's hasJoined for this connection (see the AUTH frame) rather
  // than from anything the request claims. Asking for the op by name does
  // not get round the panel not being offered.
  if (OWNER_OPS.has(op) && !config.isOwner(who && who.uuid)) {
    log("admin", op, "REFUSED for", who.name || who.uuid || "an unknown account");
    return { ok: false, error: "Only the relay's owner can change these." };
  }
  log("admin", op, "by", who.name || who.uuid);
  return fn(req, who);
}

// The control-channel handler, run on a TLS socket (see the demuxing listener
// below — the same port also serves plain-HTTP resource-pack requests).
// Whether to say something about this address now: once an hour each.
const _toldAbout = new Map();
function quietlyOnce(who) {
  const now = Date.now();
  const last = _toldAbout.get(who) || 0;
  if (now - last < 60 * 60 * 1000) return false;
  _toldAbout.set(who, now);
  if (_toldAbout.size > 5000) _toldAbout.clear();
  return true;
}

function handleControl(sock) {
  // CRITICAL for latency: disable Nagle so muxed game packets aren't buffered.
  try { sock.setNoDelay(true); } catch { /* ignore */ }
  const state = { authed: false, host: null, domain: DOMAIN, streams: new Map(), nextStream: 1, serverId: null, want: null, wantDomain: DOMAIN, localPort: null, queryDomains: false };
  const send = (type, streamId, payload) => { try { sock.write(encodeFrame(type, streamId, payload)); } catch { /* ignore */ } };

  const decode = createDecoder(async (type, streamId, payload) => {
    if (type === T.HELLO) {
      let info = {}; try { info = JSON.parse(payload.toString()); } catch { /* ignore */ }
      state.want = String(info.subdomain || "").toLowerCase().trim();
      state.wantDomain = String(info.domain || DOMAIN).toLowerCase().trim();
      state.localPort = info.localPort;
      state.queryDomains = !!info.queryDomains;
      // A sync session authenticates and then does nothing but read/write this
      // account's own stored data — it never registers an address.
      state.syncOnly = !!info.sync;
      state.serverId = crypto.randomBytes(16).toString("hex");
      send(T.CHALLENGE, 0, Buffer.from(JSON.stringify({ serverId: state.serverId })));
      return;
    }
    if (type === T.AUTH) {
      let info = {}; try { info = JSON.parse(payload.toString()); } catch { /* ignore */ }
      // SECURITY: identity is established ONLY by Mojang's hasJoined for the
      // per-connection random serverId. The resulting profile.id is the sole
      // source of truth — nothing the client sends (uuid, "isAdmin", …) is
      // trusted. A modified app cannot forge another account's session.
      const profile = await hasJoined(info.username || "", state.serverId || "");
      if (!profile || !profile.id) { send(T.ERROR, 0, Buffer.from(JSON.stringify({ message: "Premium verification failed" }))); return sock.destroy(); }
      const uuid = String(profile.id).replace(/-/g, "").toLowerCase();
      const isAdmin = adminUuids.has(uuid);
      // Verified, so this account really is using the launcher right now.
      markSeen(uuid, profile.name);
      state.uuid = uuid;
      state.name = profile.name;
      try { noteHost(uuid, sock.remoteAddress); } catch { /* not worth failing over */ }

      // Sync-only: the verified UUID is all this needs. No address is claimed,
      // so none of the domain rules below apply.
      if (state.syncOnly) {
        state.authed = true;
        state.syncUuid = uuid;
        send(T.WELCOME, 0, Buffer.from(JSON.stringify({ sync: true })));
        return;
      }

      // Admin-only: just querying which domains they may use (for the dropdown).
      if (state.queryDomains) {
        const domains = isAdmin ? (CF.enabled ? [...new Set([DOMAIN, ...(await cfListZones()).map(z => z.name)])] : [DOMAIN]) : [];
        send(T.DOMAINS, 0, Buffer.from(JSON.stringify({ isAdmin, domains })));
        return sock.destroy();
      }

      const domain = state.wantDomain || DOMAIN;
      // Validate the claim against the VERIFIED identity.
      if (isAdmin) {
        const zones = CF.enabled ? (await cfListZones()).map(z => z.name) : [];
        if (domain !== DOMAIN && !zones.includes(domain)) {
          send(T.ERROR, 0, Buffer.from(JSON.stringify({ message: "That domain isn't managed by this relay" }))); return sock.destroy();
        }
      } else {
        if (domain !== DOMAIN || !nonAdminSubAllowed(state.want, profile.name)) {
          send(T.ERROR, 0, Buffer.from(JSON.stringify({ message: `You can only use <name>.${profile.name}.${DOMAIN} or ${profile.name}.${DOMAIN}` }))); return sock.destroy();
        }
      }
      const fullHost = state.want ? `${state.want}.${domain}` : domain;
      if (hosts.has(fullHost)) { send(T.ERROR, 0, Buffer.from(JSON.stringify({ message: "That address is already in use right now" }))); return sock.destroy(); }
      state.authed = true; state.host = fullHost; state.domain = domain;
      // The owner is kept with the registration: the admin panel's Relay
      // list is "who, when, and is it still up", and the connection is the
      // only place that knows the who.
      hosts.set(fullHost, {
        send, streams: state.streams, nextStream: () => state.nextStream++,
        uuid: state.uuid, name: state.name, at: Date.now(), port: state.localPort || null,
      });
      recentSubs[fullHost] = { last: Date.now(), uuid, name: profile.name };
      saveState();
      log("registered", fullHost, "->", profile.name, isAdmin ? "(admin)" : "");
      send(T.WELCOME, 0, Buffer.from(JSON.stringify({ address: fullHost, port: MC_PORT })));
      return;
    }
    // The one question answered before any account is proved: which Google
    // client to sign in with. It is the same for everyone and every installed
    // copy carries it, so it needs no identity -- and requiring one meant
    // Cloud syncing could not even start without a Microsoft account, though
    // only the accounts file's key has anything to do with one. Over this
    // TLS connection, not plain HTTP, so nobody in between can swap in a
    // client of their own.
    //
    // And the key half for synced accounts tied to a GOOGLE account, which
    // proves itself differently: with the Google sign-in, which Google is
    // asked about (see googleKeyHalf).
    if (!state.authed && type === T.CLOUD) {
      let req = {}; try { req = JSON.parse(payload.toString()); } catch { /* ignore */ }
      const op = String(req.op || "");
      let out;
      try {
        out = op === "config" ? handleCloud({ op: "config" }, null)
          : op === "secret-google" ? await googleKeyHalf(req.idToken)
            : { ok: false, error: "Sign in with a Microsoft account first." };
      } catch (e) { out = { ok: false, error: String(e && e.message || e) }; }
      send(T.CLOUD_DATA, streamId, Buffer.from(JSON.stringify(out)));
      return;
    }
    if (!state.authed) return sock.destroy();
    if (type === T.SUGGEST) {
      let req = {}; try { req = JSON.parse(payload.toString()); } catch { /* ignore */ }
      let out;
      try { out = handleSuggest(req, { uuid: state.uuid, name: state.name }); }
      catch (e) { out = { ok: false, error: String(e && e.message || e) }; }
      send(T.SUGGEST_DATA, streamId, Buffer.from(JSON.stringify(out)));
      return;
    }
    if (type === T.THEME) {
      let req = {}; try { req = JSON.parse(payload.toString()); } catch { /* ignore */ }
      let out;
      try { out = handleTheme(req, { uuid: state.uuid, name: state.name }); }
      catch (e) { out = { ok: false, error: String(e && e.message || e) }; }
      send(T.THEME_DATA, streamId, Buffer.from(JSON.stringify(out)));
      return;
    }
    if (type === T.ALIAS) {
      let req = {}; try { req = JSON.parse(payload.toString()); } catch { /* ignore */ }
      handleAlias(req, { uuid: state.uuid, name: state.name }, adminUuids.has(state.uuid))
        .then((out) => send(T.ALIAS_DATA, streamId, Buffer.from(JSON.stringify(out))))
        .catch((e) => send(T.ALIAS_DATA, streamId, Buffer.from(JSON.stringify({ ok: false, error: String(e && e.message || e) }))));
      return;
    }
    if (type === T.CLOUD) {
      let req = {}; try { req = JSON.parse(payload.toString()); } catch { /* ignore */ }
      let out;
      try { out = handleCloud(req, { uuid: state.uuid, name: state.name }); }
      catch (e) { out = { ok: false, error: String(e && e.message || e) }; }
      send(T.CLOUD_DATA, streamId, Buffer.from(JSON.stringify(out)));
      return;
    }
    if (type === T.ADMIN) {
      let req = {}; try { req = JSON.parse(payload.toString()); } catch { /* ignore */ }
      let out;
      try { out = handleAdmin(req, { uuid: state.uuid, name: state.name }); }
      catch (e) { out = { ok: false, error: String(e && e.message || e) }; }
      send(T.ADMIN_DATA, streamId, Buffer.from(JSON.stringify(out)));
      return;
    }

    if (type === T.SEEN) {
      // Any authenticated connection may ask, because the answer is about
      // whether a public account has used this launcher — not about anything
      // private to it. Capped per request, and the caller gets exactly the
      // ids it asked about so it needs no bookkeeping.
      let req = {}; try { req = JSON.parse(payload.toString()); } catch { /* ignore */ }
      let users = {};
      try { users = lookupSeen(req.uuids); } catch { /* answer empty */ }
      send(T.SEEN_DATA, streamId, Buffer.from(JSON.stringify({ id: req.id ?? null, users })));
      return;
    }

    if (type === T.SYNC) {
      // Only ever this connection's own verified account.
      if (!state.syncUuid) return sock.destroy();
      let req = {}; try { req = JSON.parse(payload.toString()); } catch { /* ignore */ }
      const kind = String(req.kind || "skins");
      if (!SYNC_KINDS.has(kind)) {
        send(T.ERROR, 0, Buffer.from(JSON.stringify({ message: `Unknown sync kind "${kind}"` })));
        return;
      }
      if (req.op === "put") {
        try {
          syncWrite(state.syncUuid, kind, { updated: Date.now(), data: req.data ?? null });
          send(T.SYNC_DATA, 0, Buffer.from(JSON.stringify({ ok: true, updated: Date.now() })));
        } catch (e) {
          send(T.ERROR, 0, Buffer.from(JSON.stringify({ message: e.message })));
        }
        return;
      }
      const stored = syncRead(state.syncUuid, kind);
      send(T.SYNC_DATA, 0, Buffer.from(JSON.stringify({
        ok: true,
        updated: stored ? stored.updated : 0,
        data: stored ? stored.data : null,
      })));
      return;
    }
    if (type === T.DATA) { const p = state.streams.get(streamId); if (p) { try { p.write(payload); } catch { /* ignore */ } } }
    else if (type === T.CLOSE) { const p = state.streams.get(streamId); if (p) { state.streams.delete(streamId); try { p.end(); } catch { /* ignore */ } } }
    else if (type === T.PING) send(T.PONG, 0, null);
    else if (type === T.DIRECT) {
      // Host has a public (UPnP) endpoint — point DNS straight at it so players
      // connect directly instead of through the relay.
      let info = {}; try { info = JSON.parse(payload.toString()); } catch { /* ignore */ }
      if (info.ip && CF.enabled && state.host) {
        cfPointDirect(state.host, state.domain, info.ip).then(rec => { state.cfRecord = rec; if (rec) log("direct DNS", `${state.host} -> ${info.ip}`); }).catch(e => log("cf error", e.message));
      }
    }
    else if (type === T.HTTP) {
      // Register this host's pack under its URL token; served on the shared
      // HTTP_PORT. Re-registering with a new token replaces the old one.
      let info = {}; try { info = JSON.parse(payload.toString()); } catch { /* ignore */ }
      if (info.token) {
        if (state.packToken && state.packToken !== info.token) packRoutes.delete(state.packToken);
        state.packToken = info.token;
        state.httpLocalPort = info.localHttpPort;
        packRoutes.set(info.token, { state, send, localHttpPort: info.localHttpPort });
        log("pack route", String(info.token).slice(0, 8), "->", state.host, ":" + info.localHttpPort);
      }
      // Packs are served on the control port (separate from Minecraft's 25565).
      send(T.HTTP, 0, Buffer.from(JSON.stringify({ port: CONTROL_PORT })));
    }
  }, (e) => {
    // Something that finished a TLS handshake and then did not speak the
    // launcher's protocol. Nearly always a web client or an internet-wide
    // scanner trying HTTPS on an open port: "GET / HTTP/1.1" read as a frame
    // header has a length of hundreds of megabytes. Dropped either way; said
    // with who it was and what it looked like, so nobody has to guess.
    const head = e && e.head ? e.head : null;
    const text = head ? head.toString("latin1") : "";
    const web = /^(GET|POST|HEAD|PUT|OPTIONS|DELETE|PATCH|CONNECT|PRI) /.test(text);
    const who = (sock.remoteAddress || "?").replace(/^::ffff:/, "");
    // A web request over TLS is a crawler or a port scanner (Censys, Shodan
    // and the like sweep every open port, robots.txt included): dropped and
    // not mentioned, because it is noise and there is a lot of it. Anything
    // else that is not the launcher is said, once an hour per address.
    if (!web && quietlyOnce(who)) {
      log(`[control] dropped a connection from ${who}: not the launcher's protocol`
        + (e && e.message === "oversized frame" ? ` (began ${JSON.stringify(text.slice(0, 16))})` : ` (${e && e.message})`));
    }
    try { sock.destroy(); } catch { /* ignore */ }
  });

  sock.on("data", decode);
  sock.on("close", () => {
    try {
      if (state.host && hosts.get(state.host)?.send === send) {
        hosts.delete(state.host);
        // An object rather than a bare timestamp, so a address that has gone
        // still says whose it was. A file written by an older build holds
        // plain numbers, which recentSubUsed() below still reads.
        recentSubs[state.host] = { last: Date.now(), uuid: state.uuid || null, name: state.name || null };
        saveState();
        log("unregistered", state.host);
      }
      if (state.cfRecord) cfRemoveDirect(state.cfRecord); // restore wildcard -> VPS
      if (state.packToken) packRoutes.delete(state.packToken);
      for (const p of state.streams.values()) { try { p.destroy(); } catch { /* ignore */ } }
    } catch (e) { log("[close]", e.message); }
  });
  sock.on("error", () => {});
}

// Read a resource-pack HTTP request off a plain connection, then route it.
function servePackHttpConn(conn) {
  let acc = Buffer.alloc(0), done = false;
  const onData = (chunk) => {
    if (done) return;
    acc = acc.length ? Buffer.concat([acc, chunk]) : chunk;
    const nl = acc.indexOf(0x0a); // end of the HTTP request line
    if (nl < 0) { if (acc.length > 16384) { try { conn.destroy(); } catch { /* ignore */ } } return; }
    done = true; conn.removeListener("data", onData);
    servePackHttp(conn, acc);
  };
  conn.on("data", onData);
  conn.on("error", () => { /* ignore */ });
}

// The control port serves BOTH the TLS control channel AND plain-HTTP resource
// packs. Peek the first byte: 0x16 is a TLS handshake (control); an HTTP verb is
// a pack request. Nothing touches the public Minecraft port (25565).
const control = net.createServer((raw) => {
  try { raw.setNoDelay(true); } catch { /* ignore */ }
  raw.once("readable", () => {
    const chunk = raw.read(1);
    if (!chunk) { try { raw.destroy(); } catch { /* ignore */ } return; }
    raw.unshift(chunk); // put the peeked byte back for the real handler
    if (chunk[0] === 0x16) {
      // Cheap and throttled: a renewal between two connections is picked up
      // on the next one rather than at the next restart.
      reloadCertIfChanged();
      const tlsSock = new tls.TLSSocket(raw, { isServer: true, secureContext });
      tlsSock.on("error", () => { try { tlsSock.destroy(); } catch { /* ignore */ } });
      handleControl(tlsSock);
    } else if (chunk[0] >= 0x41 && chunk[0] <= 0x5a) { // ASCII 'A'–'Z' → HTTP method
      servePackHttpConn(raw);
    } else {
      try { raw.destroy(); } catch { /* ignore */ }
    }
  });
  raw.on("error", () => { /* ignore */ });
});
control.listen(CONTROL_PORT, () => log(
  `control TLS + pack HTTP on :${CONTROL_PORT}` +
  (certExpiry() ? ` (certificate good until ${certExpiry()})` : "")));

// Serve a resource-pack HTTP request (arriving on the control port). Reads the
// token from the URL (/<player>/<token>/<pack>.zip), finds the host that
// registered it, and muxes the raw connection to that host's local pack server.
function servePackHttp(conn, acc) {
  const nl = acc.indexOf(0x0a);
  const line = acc.toString("latin1", 0, nl < 0 ? acc.length : nl);
  const m = line.match(/^[A-Z]+\s+\/[^/\s]+\/([^/\s]+)\//);
  const route = m && packRoutes.get(m[1]);
  if (!route) {
    const body = "Not found";
    try { conn.end(`HTTP/1.1 404 Not Found\r\nContent-Type: text/plain\r\nContent-Length: ${body.length}\r\nConnection: close\r\n\r\n${body}`); } catch { /* ignore */ }
    return;
  }
  const st = route.state;
  const streamId = (st.nextStream++) >>> 0 || 1;
  st.streams.set(streamId, conn);
  route.send(T.OPEN, streamId, Buffer.from(JSON.stringify({ port: route.localHttpPort })));
  route.send(T.DATA, streamId, acc); // replay the request bytes we peeked
  conn.on("data", (d) => route.send(T.DATA, streamId, d));
  conn.on("close", () => { if (st.streams.delete(streamId)) route.send(T.CLOSE, streamId, null); });
  conn.on("error", () => { /* ignore */ });
}

// ───────────────────────── public MC port ───────────────────────────────
const mc = net.createServer((client) => {
  try { client.setNoDelay(true); } catch { /* ignore */ } // no Nagle → low latency
  let routed = false;
  let acc = Buffer.alloc(0);
  const onData = (chunk) => {
    if (routed) return;
    acc = Buffer.concat([acc, chunk]);
    let hs;
    try { hs = parseHandshake(acc); } catch { client.destroy(); return; }
    if (!hs) return; // wait for more bytes
    routed = true;
    client.removeListener("data", onData);
    if (hs.unknown) { client.destroy(); return; }

    const fullHost = hostFromAddress(hs.address);
    const host = hosts.get(fullHost);
    if (host) {
      // Live host — open a mux stream and replay the handshake + any extra bytes.
      const streamId = host.nextStream() >>> 0 || 1;
      host.streams.set(streamId, client);
      host.send(T.OPEN, streamId, null);
      host.send(T.DATA, streamId, acc); // includes the handshake we consumed
      client.on("data", (d) => host.send(T.DATA, streamId, d));
      client.on("close", () => { if (host.streams.delete(streamId)) host.send(T.CLOSE, streamId, null); });
      client.on("error", () => {});
    } else {
      // Not live: "offline" if used recently, else "doesn't exist".
      servePlaceholder(client, hs, nameWasUsed(fullHost) ? "offline" : "missing");
      // Re-feed any bytes that arrived after the handshake to the placeholder reader.
      const extra = acc.subarray(hs.consumed);
      if (extra.length) client.emit("data", extra);
    }
  };
  client.on("data", onData);
  client.on("error", () => {});
});
mc.listen(MC_PORT, () => log(`public Minecraft on :${MC_PORT} for *.${DOMAIN} (auth ${adminUuids.size} admins)`));
// Whether there is a Cloudflare token, and where it came from: a token
// exported in a shell is not one a service started by systemd can see.
log(CF.enabled
  ? `Cloudflare DNS: token set (from ${process.env.CF_API_TOKEN ? "CF_API_TOKEN" : "config.json / the admin panel"})`
  : "Cloudflare DNS: no token (CF_API_TOKEN, or cloudflareToken in the admin panel) -- direct connections are off; names still work through the relay");
