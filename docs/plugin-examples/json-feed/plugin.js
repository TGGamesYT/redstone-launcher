// An example updater: a JSON file somewhere decides the version.
//
// The file can look like this:
//   { "minecraft": "1.21.4", "loader": "fabric", "loaderVersion": "0.16.9" }
// and the field names are options, so any JSON with a version in it works.
//
// Only hosts listed in plugin.json's permissions.hosts can be read.

// "a.b.c" out of an object.
function pick(obj, dotted) {
  return String(dotted || "").split(".").filter(Boolean).reduce((o, k) => (o == null ? undefined : o[k]), obj);
}

launcher.addUpdater({
  id: "feed",
  name: "Version from a JSON feed",
  description: "Puts it on the version a JSON file names.",
  targets: ["instance", "server"],
  schedules: ["launch", "startup", "daily", "hours", "time"],
  defaultSchedule: "daily",
  options: [
    { id: "url", type: "text", label: "Feed URL", placeholder: "https://raw.githubusercontent.com/you/repo/main/version.json",
      hint: "Must be on a host this plugin lists in its plugin.json." },
    { id: "versionField", type: "text", label: "Version field", default: "minecraft" },
    { id: "loaderField", type: "text", label: "Loader field (optional)", default: "" },
    { id: "loaderVersionField", type: "text", label: "Loader version field (optional)", default: "" },
    { id: "latest", type: "toggle", label: "\"latest\" means the newest release", default: true },
  ],

  // ctx: { target, options, reason, minecraft, fetchJSON, fetchText }
  async check({ options, minecraft, fetchJSON }) {
    if (!options.url) return null;                    // not set up yet: change nothing
    const feed = await fetchJSON(options.url);
    const out = {};
    let version = pick(feed, options.versionField);
    if (version === "latest" && options.latest) version = minecraft.latest.release;
    if (version) out.version = String(version);
    if (options.loaderField) {
      const loader = pick(feed, options.loaderField);
      if (loader) out.loader = String(loader);
    }
    if (options.loaderVersionField) {
      const lv = pick(feed, options.loaderVersionField);
      if (lv != null) out.loaderVersion = String(lv);
    }
    return out;                                       // the launcher checks this before using it
  },
});
