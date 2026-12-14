// Accounts imported from Lunar Client (main.js accountsFromLauncherJson,
// import:accountsAdd, refreshPlayer). Lunar's accounts.json holds the
// Minecraft access token, usually without a refresh token. The import kept the
// token but marked the account for an immediate refresh, which with nothing
// to refresh with meant "sign in again" at once -- only the name came across
// in practice. Now the token is used until it expires, and a refresh token is
// taken if the file has one under any name.
import fs from "fs";
import os from "os";
import path from "path";
import { fileURLToPath } from "url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const main = fs.readFileSync(path.join(ROOT, "backend", "main.js"), "utf8");
let bad = 0;
const check = (what, got, want) => {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (!ok) bad++;
  console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`));
};
const fn = (name) => {
  const at = main.indexOf(`function ${name}(`);
  return main.slice(at, main.indexOf("\n}\n", at) + 3);
};
const lib = new Function("fs", "path", "Buffer", "devtoolsLog",
  `${fn("accessTokenExpiry")}\n${fn("accountsFromLauncherJson")}\nreturn { accessTokenExpiry, accountsFromLauncherJson };`)(fs, path, Buffer, () => { });

const b64 = (o) => Buffer.from(JSON.stringify(o)).toString("base64url");
const exp = Math.floor(Date.now() / 1000) + 20 * 3600;
const jwt = `${b64({ alg: "HS256" })}.${b64({ xuid: "1", exp })}.sig`;
check("an access token's expiry is read off the token", lib.accessTokenExpiry(jwt), exp * 1000);
check("a token that is not a JWT has none we can know", lib.accessTokenExpiry("abc"), null);

const dir = fs.mkdtempSync(path.join(os.tmpdir(), "lunar-"));
const file = path.join(dir, "accounts.json");
fs.writeFileSync(file, JSON.stringify({ accounts: {
  a: { accessToken: jwt, accessTokenExpiresAt: new Date(exp * 1000).toISOString(), localId: "a", minecraftProfile: { id: "uuid-a", name: "Steve" }, type: "Xbox" },
  b: { accessToken: jwt, localId: "b", minecraftProfile: { id: "uuid-b", name: "Alex" }, msa: { refresh_token: "M.R3_BAY.this-is-a-refresh-token-value" } },
  c: { accessToken: "0b7e1f6c-3a5d-4e2f-9c8b-7a6d5e4f3c2b", localId: "c", minecraftProfile: { id: "0b7e1f6c3a5d4e2f9c8b7a6d5e4f3c2b", name: "Offline" } },
} }));
const got = lib.accountsFromLauncherJson(file, "lunar");
check("Lunar's account comes across with its token and when it expires",
  [got[0].username, got[0].accessToken === jwt, got[0].refreshToken, got[0].tokenExpiresAt, got[0].offline], ["Steve", true, null, exp * 1000, false]);
check("a refresh token is taken wherever the file keeps it", got[1].refreshToken, "M.R3_BAY.this-is-a-refresh-token-value");
check("an offline one stays offline", [got[2].offline, got[2].accessToken], [true, null]);
fs.rmSync(dir, { recursive: true, force: true });

check("an import without a refresh token is not marked for an immediate refresh",
  /lastRefresh: a\.refreshToken \? 0 : Date\.now\(\)/.test(main), true);
check("and with no refresh token, a token still in date is used rather than asking to sign in",
  /if \(!player\.refresh\) \{[\s\S]{0,600}if \(hasToken && until && until > Date\.now\(\)/.test(main), true);

console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
