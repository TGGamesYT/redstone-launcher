// Every argument the game itself accepts, for Settings > Game's argument
// picker (game-settings.js).
//
// The list is the game's own: read from the options its start-up code
// (net.minecraft.client.main.Main) declares, in 1.8.9, 1.12.2, 1.16.5,
// 1.19.4, 1.20.1, 1.20.4, 1.21.4 and 26.4.1. `from`/`until` are the first
// and last of those it was found in, so one may be a little older than
// `from` says. The descriptions are the launcher's own: the Minecraft wiki
// does not document these.
window.GAME_ARGS = [
  // ── What you might add ────────────────────────────────────────────────
  { flag: 'demo', from: '1.8.9', desc: 'Plays the demo: a set world and a time limit of five in-game days (about 100 minutes).' },
  { flag: 'fullscreen', from: '1.8.9', desc: 'Opens the game fullscreen. The same as "Start fullscreen" above.' },
  { flag: 'width', value: 'number', from: '1.8.9', desc: "The window's width in pixels. The same as the window size above." },
  { flag: 'height', value: 'number', from: '1.8.9', desc: "The window's height in pixels. The same as the window size above." },
  { flag: 'fullscreenWidth', value: 'number', from: '1.16.5', desc: 'The screen resolution width to use when the game is fullscreen.' },
  { flag: 'fullscreenHeight', value: 'number', from: '1.16.5', desc: 'The screen resolution height to use when the game is fullscreen.' },
  { flag: 'disableMultiplayer', from: '1.16.5', desc: 'Hides Multiplayer and Realms from the title screen.' },
  { flag: 'disableChat', from: '1.16.5', desc: 'Turns the in-game chat off.' },
  { flag: 'quickPlaySingleplayer', value: 'text', hint: 'world folder name', from: '1.20.1', desc: 'Opens this world (its folder name in saves) as soon as the game has started.' },
  { flag: 'quickPlayMultiplayer', value: 'text', hint: 'host:port', from: '1.20.1', desc: 'Joins this server as soon as the game has started.' },
  { flag: 'quickPlayRealms', value: 'text', hint: 'realm id', from: '1.20.1', desc: 'Joins this Realm (its id) as soon as the game has started.' },
  { flag: 'quickPlayPath', value: 'text', hint: 'file', from: '1.20.1', desc: 'A file Quick Play writes what it did to.' },
  { flag: 'server', value: 'text', hint: 'host', from: '1.8.9', until: '1.19.4', desc: 'Joins this server once the game has started: the way before Quick Play. With --port.' },
  { flag: 'port', value: 'number', hint: '25565', from: '1.8.9', until: '1.19.4', desc: 'The port of the server --server joins.' },
  { flag: 'resourcePackDir', value: 'text', hint: 'folder', from: '1.8.9', desc: "A folder to take resource packs from instead of the instance's own." },
  { flag: 'dataPackDir', value: 'text', hint: 'folder', from: '1.16.5', until: '1.16.5', desc: 'A data packs folder. Only in some versions; the game does not say what it is for.' },
  { flag: 'proxyHost', value: 'text', hint: 'host', from: '1.8.9', desc: 'Connects to the internet through this SOCKS proxy.' },
  { flag: 'proxyPort', value: 'number', hint: '1080', from: '1.8.9', desc: "The proxy's port." },
  { flag: 'proxyUser', value: 'text', from: '1.8.9', desc: "The proxy's user name, if it asks for one." },
  { flag: 'proxyPass', value: 'text', from: '1.8.9', desc: "The proxy's password, if it asks for one." },
  { flag: 'graphicsBackend', value: ['default', 'opengl', 'vulkan'], from: '26.4.1', desc: 'Which graphics API the game draws with.' },
  { flag: 'checkGlErrors', from: '1.8.9', desc: 'Checks for OpenGL errors as the game draws and writes them to the log. For tracking down drawing problems; slower.' },
  { flag: 'vulkanValidation', from: '26.4.1', desc: "Turns on Vulkan's validation layers, which report graphics mistakes. For developers; slower." },
  { flag: 'jfrProfile', from: '1.19.4', desc: 'Records a performance profile with Java Flight Recorder from the moment the game starts, as /jfr start does.' },
  { flag: 'tracy', from: '1.21.4', desc: 'Lets the Tracy profiler connect to the game. For developers.' },
  { flag: 'tracyNoImages', from: '1.21.4', desc: 'With --tracy: leaves the frame images out of what Tracy is sent.' },
  { flag: 'offlineDeveloperMode', from: '26.4.1', desc: "A developer option for running without Mojang's online services." },
  // ── What the launcher sets itself ─────────────────────────────────────
  { flag: 'username', launcher: true, from: '1.8.9', desc: "The player's name: from the account you play with." },
  { flag: 'uuid', launcher: true, from: '1.8.9', desc: "The player's id: from the account." },
  { flag: 'accessToken', launcher: true, from: '1.8.9', desc: "The account's sign-in." },
  { flag: 'xuid', launcher: true, from: '1.19.4', desc: "The account's Xbox id." },
  { flag: 'clientId', launcher: true, from: '1.19.4', desc: 'Which launcher is starting the game.' },
  { flag: 'userType', launcher: true, from: '1.8.9', until: '1.21.4', desc: 'The kind of account.' },
  { flag: 'userProperties', launcher: true, from: '1.8.9', until: '1.21.4', desc: "The account's properties (old Twitch integration)." },
  { flag: 'profileProperties', launcher: true, from: '1.8.9', until: '1.21.4', desc: "The player profile's properties." },
  { flag: 'version', launcher: true, from: '1.8.9', desc: 'The version being played.' },
  { flag: 'versionType', launcher: true, from: '1.12.2', desc: 'Release, snapshot or a loader name; shown on the title screen.' },
  { flag: 'gameDir', launcher: true, from: '1.8.9', desc: "The instance's folder." },
  { flag: 'assetsDir', launcher: true, from: '1.8.9', desc: 'Where the sounds, languages and other assets are.' },
  { flag: 'assetIndex', launcher: true, from: '1.8.9', desc: 'Which list of assets this version uses.' },
];
