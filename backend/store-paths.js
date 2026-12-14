// Where a Microsoft Store copy of the launcher keeps its files.
//
// Imported first by main.js, before anything asks Electron for userData:
// several modules work out their folders the moment they are loaded.
//
// A packaged (MSIX) app's writes under %APPDATA% are redirected into a
// private copy that only the package sees. The launcher's files are opened by
// things outside it -- File Explorer for "Open folder", the shell for the icon
// file of a desktop shortcut -- and those would find nothing there. Turning
// the redirection off takes the restricted capability unvirtualizedResources,
// which the Store refused. So a Store copy keeps its files where a packaged
// app is meant to: its own LocalState folder,
//
//   %LOCALAPPDATA%\Packages\<package family name>\LocalState
//
// which is a real folder at a real path -- nothing redirects writes to it --
// so Explorer, Java, Gradle and shortcut icons all see the same files. It is
// also removed with the app, as the Store expects.
//
// An NSIS-installed copy keeps using %APPDATA%\Redstone Launcher.
import fs from "fs";
import path from "path";
// The default export: the named one only exists inside Electron.
import electron from "electron";

// The package family name, from the folder the package is installed in:
//   C:\Program Files\WindowsApps\<Name>_<Version>_<Arch>_<ResourceId>_<PublisherId>\...
// The family name is <Name>_<PublisherId>. A package name cannot contain an
// underscore, so the folder name splits cleanly.
export function packageFamilyName(execPath) {
  const parts = String(execPath || "").split(/[\\/]+/);
  const i = parts.findIndex(p => p.toLowerCase() === "windowsapps");
  const full = i >= 0 ? parts[i + 1] : null;
  if (!full) return null;
  const f = full.split("_");
  if (f.length !== 5 || !f[0] || !f[4]) return null;
  return `${f[0]}_${f[4]}`;
}

// The LocalState folder for this package, or null where it cannot be found
// (then the launcher stays where Electron puts it).
export function storeDataDir({ execPath, localAppData, exists = fs.existsSync }) {
  const pfn = packageFamilyName(execPath);
  if (!pfn || !localAppData) return null;
  const pkg = path.win32.join(localAppData, "Packages", pfn);
  // Windows makes this folder when the package is installed for the user.
  if (!exists(pkg)) return null;
  return path.win32.join(pkg, "LocalState");
}

export const FROM_THE_STORE = process.platform === "win32" && !!process.windowsStore;

if (FROM_THE_STORE) {
  try {
    const dir = storeDataDir({ execPath: process.execPath, localAppData: process.env.LOCALAPPDATA });
    if (dir) {
      fs.mkdirSync(dir, { recursive: true });
      electron.app.setPath("userData", dir);
    }
  } catch { /* stays in Electron's default folder */ }
}
