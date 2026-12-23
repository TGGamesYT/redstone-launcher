// A server that accepts the connection and closes it without answering:
// the ping says offline, rather than never finishing ("Pinging…" for good).
import fs from "fs";
import net from "net";
let bad = 0;
const check = (what, got, want) => {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (!ok) bad++;
  console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`));
};
const main = fs.readFileSync(new URL("../backend/main.js", import.meta.url), "utf8");
const i = main.indexOf("\nfunction pingMinecraft(");
const pingMinecraft = new Function("net", main.slice(i, main.indexOf("\n}\n", i) + 3) + "\nreturn pingMinecraft;")(net);
const serve = (onConn) => new Promise(r => { const s = net.createServer(onConn).listen(0, "127.0.0.1", () => r(s)); });

// Accepts, closes, says nothing.
const rude = await serve((c) => c.end());
const t0 = Date.now();
const r = await Promise.race([pingMinecraft("127.0.0.1", rude.address().port, 4000), new Promise(res => setTimeout(() => res("still pinging"), 6000))]);
check("accepted then closed without an answer: offline", r, { online: false });
check("and at once, not after the 4s timeout", Date.now() - t0 < 1500, true);
rude.close();

// A real answer still comes through.
const json = JSON.stringify({ description: "hi", players: { online: 1, max: 10 }, version: { name: "26.4.1" } });
const varint = (n) => { const b = []; do { let t = n & 0x7f; n >>>= 7; if (n) t |= 0x80; b.push(t); } while (n); return Buffer.from(b); };
const good = await serve((c) => c.once("data", () => {
  const s = Buffer.from(json); const body = Buffer.concat([varint(0), varint(s.length), s]);
  c.end(Buffer.concat([varint(body.length), body]));
}));
const ok = await pingMinecraft("127.0.0.1", good.address().port, 4000);
check("a server that answers is still online with its status", [ok.online, ok.raw && ok.raw.version.name], [true, "26.4.1"]);
good.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
