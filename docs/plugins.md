# Launcher plugins

A plugin can do two things:

- **Restyle the launcher**: CSS that applies to every page.
- **Add updaters to instances and servers**: an option that decides which
  Minecraft version, loader or loader version an instance or server should
  be on, and runs on a schedule the user picks ("each time it starts",
  "once a day", "every day at 06:00", and so on).

A plugin **decides**. It cannot do anything else. It cannot download a file,
put anything in a mods folder, run a program or touch the disk. When an
updater says "1.21.4 on Fabric", the launcher checks the answer and then
makes the change itself, the same way the settings would. That means getting
the game, the loader and the server jar from where it always gets them.
[What a plugin cannot do](#what-a-plugin-cannot-do) below covers this in
detail.

Two working examples are in [`plugin-examples/`](plugin-examples/).

## Installing one

Open **Settings → Advanced → Plugins**, click **Add a plugin…** and choose the
plugin's folder (the folder with `plugin.json` in it). The launcher checks
`plugin.json` and then copies the folder into its own plugins folder. Adding
a plugin does not run anything in it. **Open the plugins folder** shows
where plugins live. If you edit a plugin in place, click **Reload**
afterwards. Each plugin has an on/off switch and a **Remove** button.

The Plugins list shows each plugin's hosts ("Reads from: …"), so you can
see where a plugin is allowed to read from before you switch on one of its
updaters.

## The folder

```
my-plugin/
  plugin.json      required
  style.css        optional, any name, listed in plugin.json
  plugin.js        optional, any name, listed in plugin.json
```

### plugin.json

```json
{
  "id": "my-plugin",
  "name": "My plugin",
  "version": "1.0.0",
  "description": "What it does, in a sentence.",
  "author": "You",
  "styles": ["style.css"],
  "script": "plugin.js",
  "permissions": { "hosts": ["api.example.com"] }
}
```

| field | |
|---|---|
| `id` | 1–40 lowercase letters, digits and dashes. It must be unique and must not change: instances store their updater settings under it. |
| `name` | Shown in Settings and next to the plugin's options. |
| `styles` | One CSS file, or a list of them, inside the folder. |
| `script` | One `.js` file inside the folder. |
| `permissions.hosts` | The host names the script may read from. Leave it out if the script reads nothing. |

File names must point inside the plugin's folder. A `../` path or an
absolute path makes the plugin fail to load. Size limits: `plugin.json` is
64 KB, a script is 256 KB and styles are 512 KB.

## Styles

Every enabled plugin's CSS is added to every page after the launcher's own
styles. The custom CSS in Settings is added after that, so your own CSS
still has the last word. The theme is made of CSS variables
(`--base-color`, `--secondary-color`, `--third-color`, `--text-color`,
`--border-radius`, `--menu-bg`, and others), so a plugin that uses them
follows whatever theme the user picks.

## Updaters

A script adds updaters with `launcher.addUpdater`:

```js
launcher.addUpdater({
  id: "feed",                              // unique in this plugin
  name: "Version from a feed",             // the switch's title
  description: "Shown under it.",
  targets: ["instance", "server"],         // where it is offered
  schedules: ["launch", "daily", "time"],  // which the user may choose
  defaultSchedule: "daily",
  options: [
    { id: "url", type: "text", label: "Feed URL", placeholder: "https://…", hint: "…" },
    { id: "snapshots", type: "toggle", label: "Snapshots too", default: false },
    { id: "channel", type: "select", label: "Channel", choices: ["stable", "beta"], default: "stable" },
    { id: "offset", type: "number", label: "Offset", default: 0 },
  ],
  async check(ctx) {
    // ...
    return { version: "1.21.4", loader: "fabric", loaderVersion: "0.16.9" };
  },
});
```

An option's `id` is 1–40 letters, digits, `_` and `-`, and starts with a
letter. `type` is `text`, `number`, `toggle` or `select`.

The updater appears:

- in a **Plugins** tab in an instance's or server's settings, with a
  **Check now** button to try it;
- on the last page of the new-instance (and new-server) creator.

The user switches it on, picks when it runs and fills in its options. These
are saved with the instance or server.

### Schedules

| id | runs |
|---|---|
| `launch` | each time the instance or server starts, just before it does |
| `startup` | when the launcher opens |
| `daily` | once every 24 hours |
| `hours` | every N hours (the user picks N) |
| `time` | every day at a time the user picks |

An instance or server that is running is never changed underneath itself.
A scheduled check that comes due while it runs waits until it stops.

### check(ctx)

`ctx` contains:

| | |
|---|---|
| `target` | `{ kind: "instance" \| "server", name, version, loader, loaderVersion }`, what it is on now |
| `options` | the option values, with defaults filled in |
| `reason` | `"launch"`, `"startup"`, `"tick"` (a timed schedule) or `"manual"` (Check now) |
| `minecraft` | `{ latest: { release, snapshot }, versions: [...] }`, newest first |
| `fetchJSON(url)` | reads a URL and parses it as JSON |
| `fetchText(url)` | reads a URL as text |

`check` returns any of these fields, or `null` to change nothing:

| | must be |
|---|---|
| `version` | a Minecraft version that exists in Mojang's version list |
| `loader` | an instance: `vanilla`, `fabric`, `quilt`, `forge` or `neoforge`. A server can also use `paper`, `purpur` or `folia`. |
| `loaderVersion` | a version string (letters, digits, `.`, `+`, `_`, `-`). An empty string means "latest". |

The launcher rejects the whole answer if any field fails these rules, and
the error appears next to **Check now** and in the launcher's log. Any
other field is ignored. A check has 30 seconds to finish. If it throws, the
error message is reported the same way.

The launcher changes only what differs. A version change goes through the
same path as changing the version in the settings: mods are updated to
builds for the new version, or set aside when there is none. A loader
change on its own does not touch the mods. Choosing a sensible loader for
the instance's mods is the plugin's job.

## What a plugin cannot do

This is enforced by the launcher; it is not a guideline.

- **The script runs in a sandboxed window.** It has no Node.js, no
  `require`, no `process` and no file system. Its only object is
  `launcher`.
- **It has no network of its own.** The window blocks every request it
  makes itself, including `fetch`, `XMLHttpRequest`, images and WebSockets.
  `fetchText` and `fetchJSON` are its only way out, and they work only:
  - over `https://`;
  - to the hosts listed in `permissions.hosts`;
  - with GET requests, no redirects, answers up to 1 MB, read as text;
  - for 15 seconds per request.

  Nothing a script fetches is written to disk.
- **It can only answer with a decision.** There is no way to give the
  launcher a URL, a file or a jar to download or run. The answer is limited
  to the three fields above, and each one is checked.
- **A plugin cannot choose a server's "Your own jar".** Only the user can
  pick a jar of their own.

Styles are CSS and nothing else. Like the custom CSS in Settings, they can
hide or move anything, and they can load images and fonts from the web
with `url(…)`. They cannot run code.

## Trying one out

1. Put the folder anywhere, then add it from **Settings → Advanced →
   Plugins**.
2. Open an instance's settings and go to **Plugins**. Switch the updater
   on, fill in its options and click **Check now**. The text next to the
   button shows what changed, or why the check failed.
3. Click **Save** to keep the updater on its schedule.

When you change the plugin's files, click **Reload** in Settings (or
restart the launcher).
