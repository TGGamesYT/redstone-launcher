// The launcher's own copy of every argument Minecraft: Java Edition takes,
// for Settings > Game's argument pickers (game-settings.js): the game's own
// (after the main class) and the Java ones (before it).
//
// The pickers read the wiki page itself first (wiki:page) and show its list
// and its descriptions; this fills in what the page's tables do not carry
// (the choices a value has, when a current argument was added, which the
// launcher sets itself), and is the whole list when the wiki cannot be read.
//
// Taken from the Minecraft Wiki's "Java Edition client command line arguments"
// (https://minecraft.wiki/w/Java_Edition_client_command_line_arguments,
// CC BY-NC-SA 3.0): which arguments there are, their values and the versions
// they were added and removed in. The descriptions are summaries of the
// page's, in the launcher's words. Also checked against the game's own
// start-up code in 1.8.9 to 26.4.1, which accepts an argument it does not
// know and ignores it ("Completely ignored arguments").
//
//   value: 'number' | 'text' | [choices]; optional: the value may be left out
//   launcher: set by the launcher itself, shown but not offered
window.WIKI_ARGS_URL = 'https://minecraft.wiki/w/Java_Edition_client_command_line_arguments';

window.GAME_ARGS = [
  // ── What you might add ────────────────────────────────────────────────
  { flag: 'demo', added: '12w16a', desc: 'Plays the demo.' },
  { flag: 'fullscreen', added: '1.6.1 (13w16a)', desc: 'Starts fullscreen. The same as "Start fullscreen" above.' },
  { flag: 'width', value: 'number', hint: '854', added: '13w25a', desc: "The window's width when it opens (854 if not given). The same as the window size above." },
  { flag: 'height', value: 'number', hint: '480', added: '13w25a', desc: "The window's height when it opens (480 if not given). The same as the window size above." },
  { flag: 'fullscreenWidth', value: 'number', added: '1.13 (17w43a)', desc: "The fullscreen resolution's width, written to the options the first time the game starts. Has to be one the in-game slider offers." },
  { flag: 'fullscreenHeight', value: 'number', added: '1.13 (17w43a)', desc: "The fullscreen resolution's height, with --fullscreenWidth." },
  { flag: 'disableMultiplayer', added: '1.16 (20w21a)', desc: 'Turns off the Multiplayer and Realms buttons.' },
  { flag: 'disableChat', added: '1.16 (20w21a)', desc: 'Stops sending and seeing chat and private messages in multiplayer and LAN worlds; commands and server messages still work. Most servers send chat as server messages, so it often does little.' },
  { flag: 'quickPlaySingleplayer', value: 'text', optional: true, hint: 'world folder (or empty)', added: '1.20 (23w14a)', desc: 'Opens this world (its folder name) once the game has started. Since 1.21.6 the name can be left out for the world played last.' },
  { flag: 'quickPlayMultiplayer', value: 'text', hint: 'host[:port]', added: '1.20 (23w14a)', desc: 'Joins this server once the game has started.' },
  { flag: 'quickPlayRealms', value: 'text', hint: 'Realm id', added: '1.20 (23w14a)', desc: 'Joins this Realm once the game has started.' },
  { flag: 'quickPlayPath', value: 'text', hint: 'file', added: '1.20 (23w14a)', desc: "Where Quick Play writes its log, inside the instance's folder." },
  { flag: 'resourcePackDir', value: 'text', hint: 'folder', added: '13w25b', desc: "A resource packs folder instead of the instance's own resourcepacks." },
  { flag: 'proxyHost', value: 'text', hint: 'host', added: '1.6.1 (13w16a)', desc: "Sends the game's connections through this proxy." },
  { flag: 'proxyPort', value: 'number', hint: '8080', added: '1.6.1 (13w16a)', desc: "The proxy's port (8080 if not given)." },
  { flag: 'proxyUser', value: 'text', added: '1.6.1 (13w16a)', desc: "The proxy's user name; needed for multiplayer through a proxy that asks for one." },
  { flag: 'proxyPass', value: 'text', added: '1.6.1 (13w16a)', desc: "The proxy's password, with --proxyUser." },
  { flag: 'graphicsBackend', value: ['default', 'opengl', 'vulkan'], added: '26.2 Snapshot 2', desc: 'Which graphics API the game draws with.' },
  { flag: 'vulkanValidation', added: '26.2 Snapshot 1', desc: 'Reports Vulkan errors instead of ignoring them, and names the GPU calls for debugging.' },
  { flag: 'renderDebugLabels', added: '1.21.5 (25w09a)', removed: '26.4.1-rc1', desc: 'Names the GPU calls so they can be told apart in a graphics debugger.' },
  { flag: 'jfrProfile', added: '1.19.4 or earlier', desc: 'Starts profiling with JDK Flight Recorder as the game launches.' },
  { flag: 'tracy', added: '1.21.2 (24w37a)', desc: 'Starts profiling with Tracy as the game launches.' },
  { flag: 'tracyNoImages', added: '1.21.2 (24w37a)', desc: "With --tracy: no frame images in Tracy's timeline." },
  { flag: 'offlineDeveloperMode', added: '1.21.9 (25w31a)', desc: 'Starts in offline developer mode.' },
  { flag: 'checkGlErrors', added: '1.8 (14w25a)', desc: 'Accepted and ignored: does nothing.' },
  { flag: 'server', value: 'text', hint: 'host', added: '1.6.1 (13w16a)', removed: '1.20 (23w14a)', desc: 'Joins this server once the game has started: what --quickPlayMultiplayer replaced. The launcher uses it itself to join a server on those versions.' },
  { flag: 'port', value: 'number', hint: '25565', added: '1.6.1 (13w16a)', removed: '1.20 (23w14a)', desc: "The port of the server --server joins." },
  { flag: 'dataPackDir', value: 'text', hint: 'folder', added: '1.16-pre1', removed: '21w14a', desc: 'Accepted and ignored: did nothing.' },
  { flag: 'tweakClass', value: 'text', hint: 'class', versionsText: 'launch wrapper versions (1.5.2 and before)', desc: 'A class that changes the game as it starts (a launch wrapper tweaker), for versions that start through the launch wrapper.' },
  // ── What the launcher sets itself ─────────────────────────────────────
  { flag: 'username', launcher: true, added: '1.6.1 (13w16a)', desc: "The player's name: from the account you play with. It has to match the account for multiplayer." },
  { flag: 'uuid', launcher: true, added: '1.7.2 (13w36a)', desc: "The player's id: from the account." },
  { flag: 'accessToken', launcher: true, added: '13w38a', desc: "The account's sign-in. Without a good one, singleplayer works and multiplayer does not." },
  { flag: 'xuid', launcher: true, added: '1.18 (21w38a)', desc: "The account's Xbox user id." },
  { flag: 'clientId', launcher: true, added: '1.18 (21w38a)', desc: 'The id telemetry is sent under.' },
  { flag: 'userType', launcher: true, added: '1.7.3', removed: '1.21.9 (25w31a)', desc: 'How the account signs in: msa (Microsoft), mojang or legacy.' },
  { flag: 'userProperties', launcher: true, added: '1.7.4 (13w47a)', removed: '25w32a', desc: "The account's properties." },
  { flag: 'profileProperties', launcher: true, added: '1.8.1-pre1', removed: '25w32a', desc: "The player profile's properties." },
  { flag: 'version', launcher: true, added: '13w23a', desc: 'The version name, shown in the debug screen and crash reports.' },
  { flag: 'versionType', launcher: true, added: '1.9 (16w05b)', desc: 'release, snapshot, old_beta or old_alpha (a loader puts its own name here).' },
  { flag: 'gameDir', launcher: true, added: '13w24a', desc: "The instance's folder." },
  { flag: 'assetsDir', launcher: true, added: '13w24a', desc: 'The folder with the assets (sounds, languages and the rest).' },
  { flag: 'assetIndex', launcher: true, added: '13w49a', desc: 'Which list of assets the version uses.' },
  { flag: 'session', launcher: true, added: '13w16a', removed: '13w41a', desc: 'The sign-in, before --accessToken.' },
  { flag: 'workDir', launcher: true, added: '13w16a', removed: '13w24a', desc: 'The game folder, before --gameDir.' },
];

// Java's own arguments: `prefix` is the start of the argument, a value
// following it directly (-Xss1M); one with no `value` is added as it is.
window.JVM_ARGS = [
  { prefix: '-Xss', value: 'text', hint: '1M', desc: "Memory for each thread's stack, in bytes (K, M or G after the number)." },
  { prefix: '-XX:HeapDumpPath=MojangTricksIntelDriversForPerformance_javaw.exe_minecraft.exe.heapdump', desc: "Said to make Intel's drivers on a laptop with two graphics chips use the stronger one (the wiki's source is a Reddit comment). Windows." },
  { prefix: '-XstartOnFirstThread', desc: 'Starts Java on its first thread. Some versions need it on macOS; on others it leaves the game not responding. The launcher adds it itself where a version asks.' },
  { prefix: '-Xms', launcher: true, desc: 'Memory to start with: the memory slider above (or the instance\'s own).' },
  { prefix: '-Xmx', launcher: true, desc: 'The most memory the game may use: the memory slider above (or the instance\'s own).' },
  { prefix: '-Djava.library.path=', launcher: true, desc: "Where the version's natives are." },
  { prefix: '-Djna.tmpdir=', launcher: true, desc: 'Where Java Native Access puts its temporary files.' },
  { prefix: '-Dorg.lwjgl.system.SharedLibraryExtractPath=', launcher: true, desc: "Where LWJGL's natives go." },
  { prefix: '-Dio.netty.native.workdir=', launcher: true, desc: "Where Netty's natives go." },
  { prefix: '-Dminecraft.launcher.brand=', launcher: true, desc: 'The launcher\'s name, in crash reports and telemetry.' },
  { prefix: '-Dminecraft.launcher.version=', launcher: true, desc: "The launcher's version (the game ignores it)." },
];
