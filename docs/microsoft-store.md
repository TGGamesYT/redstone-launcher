# Putting the launcher on the Microsoft Store

Every push that releases a new version already builds Windows, Linux and
macOS. Once the settings below are in place, the Windows job also packs the
same app as an **MSIX** (`scripts/build-msix.mjs`) and **submits it to the
Microsoft Store** with Microsoft's own Store CLI. Until they are in place,
those steps are skipped and nothing else changes.

There are four parts: a Partner Center account, the app reserved in it, an
Entra ID (Azure AD) app that lets GitHub submit on your behalf, and the
first submission, which has to be made by hand.

---

## 1. A Partner Center developer account

1. **As an individual** (free): go to <https://storedeveloper.microsoft.com>,
   press **Get started for free** and pick **Individual developer**. Sign in
   with a **personal** Microsoft account (outlook.com, hotmail, Xbox and so
   on). A work or school account does not work for this.
   **As a company**: the same page, **Company**, and here it is a work
   (Entra ID) account.
2. Keep using that same account. Only the account that signed up owns the
   developer account: any other one gets **"Access restricted"** on every
   Partner Center page, and so does the old
   `partner.microsoft.com/dashboard/registration` link, which is not the way
   in for individuals any more.
3. Finish the identity verification it asks for. **Apps & Games** can take
   5 to 30 minutes to appear afterwards; refresh until it does. Company
   accounts can take a few days. Problems with the sign-up itself go to
   storesupport@service.microsoft.com.

## 2. Reserve the app and read its identity

1. Partner Center → **Apps and games** → **New product** → **MSIX or PWA app**.
2. Reserve the name **Redstone Launcher**, or whatever it should be called in
   the Store.
3. Open the product → **Product management** → **Product identity**. Four of
   the values on that page are needed:

   | On the page                         | What it looks like                         |
   |-------------------------------------|--------------------------------------------|
   | Package/Identity/Name               | `12345YourName.RedstoneLauncher`           |
   | Package/Identity/Publisher          | `CN=1A2B3C4D-....`                         |
   | Package/Properties/PublisherDisplayName | `Your Name`                            |
   | Store ID                            | `9NXXXXXXXXXX` (12 characters)             |

## 3. Let GitHub submit for you

The Store CLI uses the Partner Center submission API, which signs in as an
Entra ID application rather than as you.

> **An individual account has no Entra directory**, so User management says
> to sign in with Microsoft Entra ID and then turns your personal account
> away ("You can't sign in here with a personal account"). Two ways on:
>
> - **Skip this part.** Set only the three variables in step 4, leave the
>   secrets out, and every release still builds the MSIX as a workflow
>   artifact (`redstone-launcher-msix`), which you upload in Partner Center
>   on a new submission. Nothing else changes.
> - **Make a directory of your own** and associate it: a free Azure account
>   (<https://azure.microsoft.com/free>) creates one; in
>   <https://entra.microsoft.com> add a user such as
>   `admin@<directory>.onmicrosoft.com` with the Global Administrator role;
>   then in Partner Center **Account settings → Tenants → Associate**, sign in
>   as that user. It is not certain an individual account accepts one; if it
>   does not, the first way is what is left.

1. Partner Center → the gear icon → **Account settings** → **User
   management** → **Microsoft Entra applications** → **Create Microsoft
   Entra application**. If it asks you to associate a tenant first, follow
   its link and do that.
2. Give it the role **Manager**. **Developer** may also work; Manager is
   the one Microsoft's own instructions use.
3. On the app's page:
   - copy the **Tenant ID** and the **Client ID**;
   - **Add new key** and copy the key immediately. That is the **client
     secret**, and it is shown only once.
4. Partner Center → **Account settings** → **Legal info** → **Developer**
   tab → copy the **Seller ID**.

## 4. Put them in GitHub

Repository → **Settings** → **Secrets and variables** → **Actions**.

**Variables** (not secret: anyone can see them on the Store listing). Secrets
under the same names also work:

| Name                              | Value                                      |
|-----------------------------------|--------------------------------------------|
| `MS_STORE_IDENTITY_NAME`          | Package/Identity/Name                      |
| `MS_STORE_PUBLISHER`              | Package/Identity/Publisher (with `CN=`)    |
| `MS_STORE_PUBLISHER_DISPLAY_NAME` | Package/Properties/PublisherDisplayName    |

**Secrets**:

| Name                       | Value                              |
|----------------------------|------------------------------------|
| `MS_STORE_PRODUCT_ID`      | the Store ID (`9N...`)             |
| `MS_STORE_TENANT_ID`       | the Entra application's Tenant ID  |
| `MS_STORE_CLIENT_ID`       | the Entra application's Client ID  |
| `MS_STORE_CLIENT_SECRET`   | the key from step 3                |
| `MS_STORE_SELLER_ID`       | the Seller ID                      |

With only the three variables set, every release builds the MSIX and keeps
it as a workflow artifact (`redstone-launcher-msix`) without submitting it.
With the secrets set as well, it is submitted.

## 5. The first submission is made by hand

The submission API can only *update* an app that already has a submission.
The first one is done in Partner Center:

1. GitHub → **Actions** → **Build the MSIX (by hand)** → **Run workflow**
   (leave "submit" unticked). When it finishes (about ten minutes), open the
   run and download **redstone-launcher-msix** under Artifacts; the
   `.msix` is inside the zip.
2. Partner Center → the product → **Start your submission**, and fill in:
   - **Pricing and availability**: Free; the markets.
   - **Properties**: category *Utilities & tools* or *Games → Simulation*.
     Privacy policy URL: the published PRIVACY.md.
   - **Age ratings**: the IARC questionnaire.
   - **Packages**: upload the `.msix` from step 1.
   - **Store listings**: description, screenshots (at least one, 1366×768
     or larger), the logo.
   - **Submission options → Restricted capabilities**: the package asks for
     one, `runFullTrust`, and certification wants a reason for it. Something
     like: *"A desktop (Win32) application packaged with MSIX; it starts the
     Java runtime and the game as separate processes."*
     (It used to ask for `unvirtualizedResources` too. Certification refused
     it, and it is no longer needed: see "Where its files are" below.)
3. Submit. Certification usually takes from a few hours to three working
   days.

After that, every release that bumps the version submits itself.

---

---

## The Rust beta in the Store (a package flight)

The Rust (Tauri) edition is never submitted to the Store automatically. The
Store's way to offer a beta is a **package flight**: an extra package on the
*same* product, given only to the testers you list. Everyone else keeps
getting the normal (Electron) package.

Because it's the same product and the same package identity, a tester's copy
keeps its files: both editions keep them in the package's LocalState folder
(`backend/store-paths.js`, and `crates/redstone-core/src/paths.rs` on the
tauri branch).

**Before you start:** the normal Electron package has to be published in the
Store first (section 5). A flight can only be added to an app that's already
live.

1. **Build the package.** On GitHub, go to **Actions → Build the MSIX (by hand,
   Tauri beta) → Run workflow**, and pick the **tauri** branch. When it
   finishes, download the `redstone-launcher-msix` artifact. Inside is
   `Redstone-Launcher.msix`.
   - It uses the same Store identity variables as the Electron package
     (section 4).
   - The app inside knows it is the `rust` channel (from betas.json), so its
     Settings → Update channel shows it as "this edition".
2. **Make the testers' list.** In Partner Center, open the app, then
   **Package flights → New package flight**. Give it a name (e.g. *Rust
   beta*). Under **Flight groups**, create a **known user group**: the
   Microsoft account email addresses of the testers. Only people on that list
   ever get the flight. Save.
3. **Upload the package.** In the flight's submission, open **Packages** and
   upload `Redstone-Launcher.msix`, then **Submit to the Store**. It goes
   through certification like any submission.
4. **Versions.** A tester gets whichever package has the highest version
   they're allowed: the flight's or the normal one.
   - The Rust edition is 2.x and the Electron edition 1.x, so testers get the
     beta.
   - If the Electron edition ever passes the Rust edition's number, testers
     would move back to it.
5. **Letting people in.** Someone who wants the beta asks you; you add their
   email to the known user group. Their copy then updates itself to the flight
   package. This is the text under **Settings → General → Update channel** in
   a Store copy, taken from `betas.json` → `channels[].store.how`, so you can
   reword it there (for example, to name where to ask).
6. **Going back to Stable.** Remove them from the group.
   - The Store doesn't move an installed copy to a *lower* version by itself,
     so they then uninstall Redstone Launcher and install it from the Store
     again. Their files stay in LocalState only if the uninstall keeps them,
     which Windows normally doesn't, so a Cloud sync or export first is wise.
   - This text comes from `betas.json` → `channels[].store.leave`. Adjust it
     if you'd rather put it differently.
7. **Each new beta version:** run step 1 again, open the flight, **Update**
   its submission with the new package, and submit. There's no automatic
   submission on this branch: `tauri-build.yml` only makes the GitHub beta
   release, and `msix.yml` here has no submit option.

Things to know:
- **The Rust edition needs Microsoft Edge WebView2.** Windows 11 always has
  it, and up-to-date Windows 10 almost always does. An MSIX can't install it
  for you, so a PC without it can't open the beta.
- **A Store copy never updates or switches itself**, in either edition. Its
  Update channel setting only explains how to get each channel.
- The Partner Center page names above are from Microsoft's documentation as I
  know it, and may be worded slightly differently now.

---

## Does MSIX break anything in the launcher?

Not after the changes that went in with this. Each of the points below would
have broken something:

- **Self-updating.** The launcher downloads and runs its NSIS installer.
  From the Store that would put a second copy of the launcher beside the
  first, the install folder is read-only, and the Store's rules forbid it
  anyway. A Store copy (Electron reports `process.windowsStore`) now never
  checks for, downloads or installs an update; the Store updates it.
- **`redstonelauncher://` links**, which is what desktop shortcuts to
  instances and servers are. A packaged app cannot register a protocol at
  run time. The protocol is declared in the package manifest instead.
- **Where its files are.** By default a packaged app's writes to `%APPDATA%`
  are quietly redirected to a private copy. The launcher, the game it starts
  and its Java would see them; File Explorer ("Open folder") and the icon
  files of desktop shortcuts would not. Turning that redirection off takes
  the restricted capability `unvirtualizedResources`, which certification
  refused. So a Store copy does not keep its files in `%APPDATA%` at all: it
  keeps them in its package's own folder,
  `%LOCALAPPDATA%\Packages\<package family name>\LocalState`, which is a
  real folder that nothing redirects, so Explorer, Java, Gradle and shortcut
  icons all see the same files (`backend/store-paths.js`). Windows removes
  it when the app is uninstalled.
- **Nothing writes into the install folder**, which is read-only under MSIX.
  This was checked: the launcher only reads from it.

Things that work differently but do not break:

- The **app icon** setting still changes the window and taskbar icon while
  the launcher is open. The Start menu tile, and the icon of a pinned
  taskbar entry, are the package's own and stay the launcher's logo.
- The Store version and an NSIS-installed one can both be on a computer at
  the same time, each with its own files: the installed one in
  `%APPDATA%\Redstone Launcher`, the Store one in its package folder. They
  do not see each other's instances or accounts.
- A Store copy leaves the desktop's and Start menu's `.lnk` shortcuts alone
  when the app icon is changed: those belong to an NSIS-installed copy, and
  the Store copy's own tile is the package's.

One thing worth knowing before submitting: Store policy 10.2.2 forbids an app
from downloading code that changes what the app itself does. A launcher
downloads the game, mods and Java, which is the app's described purpose
rather than a change to it, and launchers such as CurseForge's are on the
Store. Certification still decides case by case, so the description should
say plainly that the launcher downloads and runs Minecraft, mod loaders and
mods.
