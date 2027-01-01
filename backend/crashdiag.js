// What made a game die -- only as far as something the game, Java or the
// system wrote actually says. Nothing here guesses a cause:
//
// - an exit code gets its documented name (STATUS_ACCESS_VIOLATION, SIGKILL)
//   and nothing more: a number does not say WHY;
// - a module is blamed only when Java's hs_err file ("Problematic frame") or
//   Windows' Application Error record ("Faulting module name") names it;
// - memory is blamed only when an OutOfMemoryError, Java's own "insufficient
//   memory" or a driver's out-of-memory error was written down;
// - with dev logging, what the game's main thread was running, read off the
//   Java agent's stack snapshot (tools/devlog-agent).
//
// Pure. The Tauri edition has the same logic in
// crates/redstone-core/src/crashdiag.rs; keep the two in step.
export function exitMeaning(code) {
  const hex = "0x" + (code >>> 0).toString(16).toUpperCase().padStart(8, "0");
  const win = {
    0xC0000005: ["access-violation", "STATUS_ACCESS_VIOLATION", "native code read or wrote memory it had no access to"],
    0xC0000409: ["fail-fast", "STATUS_STACK_BUFFER_OVERRUN", "native code ended the process with a fail-fast"],
    0xC00000FD: ["stack-overflow", "STATUS_STACK_OVERFLOW", "native code ran out of stack"],
    0xC0000374: ["heap-corruption", "STATUS_HEAP_CORRUPTION", "Windows found the process's native heap corrupted"],
    0xC000001D: ["illegal-instruction", "STATUS_ILLEGAL_INSTRUCTION", "the processor met an instruction it does not have"],
    0xC0000017: ["native-oom", "STATUS_NO_MEMORY", "Windows could not give the process memory"],
    0xC000012D: ["native-oom", "STATUS_COMMITMENT_LIMIT", "the system's memory commit limit was reached"],
  }[code >>> 0];
  if (win) return [win[0], `${win[1]} (${hex}): ${win[2]}`];
  const sig = { 129: "SIGHUP", 130: "SIGINT", 131: "SIGQUIT", 132: "SIGILL", 133: "SIGTRAP", 134: "SIGABRT",
    135: "SIGBUS", 136: "SIGFPE", 137: "SIGKILL", 139: "SIGSEGV", 143: "SIGTERM" }[code];
  if (!sig) return null;
  const key = { SIGSEGV: "segfault", SIGBUS: "segfault", SIGKILL: "killed", SIGABRT: "abort" }[sig] || "signal";
  return [key, `ended by signal ${sig} (${code} = 128 + ${code - 128})`];
}

export function faultingModule(hsErr, winEvent) {
  if (hsErr) {
    const lines = hsErr.split(/\r?\n/);
    const i = lines.findIndex(l => l.includes("Problematic frame:"));
    if (i >= 0 && lines[i + 1] != null) {
      let m = /#\s+([CJjVv])\s+\[([^+\]\s]+)/.exec(lines[i + 1]);
      if (m) return { name: m[2], java: m[1] === "J" || m[1] === "j" };
      m = /#\s+[Jj]\s+\S+\s+(\S+)/.exec(lines[i + 1]);
      if (m) return { name: m[1], java: true };
    }
  }
  const m = winEvent && /^\s*Faulting module name:\s*([^,\r\n]+)/im.exec(winEvent);
  return m ? { name: m[1].trim(), java: false } : null;
}

// Whose file a native module is, by its name. Identity only.
export function moduleOwner(mod) {
  const l = String(mod).toLowerCase();
  const has = (xs) => xs.some(x => l.includes(x));
  if (has(["atio6axx", "atioglxx", "atig6pxx", "atiumd", "amdxc", "amdvlk", "aticfx", "amdihk"])) return ["gpu-amd", "the AMD graphics driver"];
  if (has(["nvoglv", "nvwgf2", "nvd3dum", "nvcuda", "libnvidia"])) return ["gpu-nvidia", "the NVIDIA graphics driver"];
  if (has(["ig9icd", "ig7icd", "ig75icd", "ig8icd", "igxelpicd", "igd10", "igdumd", "igc64", "igvk"])) return ["gpu-intel", "the Intel graphics driver"];
  if (has(["radeonsi_dri", "iris_dri", "i965_dri", "nouveau_dri", "swrast_dri", "libgallium", "libglx_mesa", "zink_dri", "crocus_dri"])) return ["gpu-mesa", "the Mesa graphics driver"];
  if (has(["opengl32"])) return ["gpu-generic", "Windows' OpenGL library (opengl32.dll)"];
  if (has(["rtsshooks"])) return ["overlay", "the RivaTuner Statistics Server overlay"];
  if (has(["gameoverlayrenderer"])) return ["overlay", "the Steam overlay"];
  if (has(["discordhook"])) return ["overlay", "the Discord overlay"];
  if (has(["graphics-hook"])) return ["overlay", "OBS's game capture"];
  if (has(["nvspcap"])) return ["overlay", "NVIDIA's ShadowPlay capture"];
  if (has(["lwjgl", "glfw"])) return ["lwjgl", "LWJGL/GLFW, the game's window and OpenGL bindings"];
  if (has(["openal", "soft_oal"])) return ["audio", "OpenAL, the game's audio library"];
  if (has(["jvm.dll", "libjvm"])) return ["jvm", "the Java VM itself"];
  if (has(["ntdll"])) return ["ntdll", "ntdll.dll, Windows' core library"];
  if (has(["kernelbase"])) return ["kernelbase", "KernelBase.dll, a Windows library"];
  return null;
}

// What a stack shows the thread running, in words: the calls themselves
// (LWJGL and the JDK are never obfuscated), plus the package on top of the
// stack when it is not the game's or a library's.
export function activity(frames) {
  const joined = frames.join("\n");
  const has = (x) => joined.includes(x);
  let what = "";
  if (has("glTexImage") || has("glTexSubImage") || has("TextureUtil") || has("NativeImage._upload") || has("NativeImage.upload")) what = "uploading a texture to the graphics card";
  else if (has("stbi_load") || has("STBImage") || has("NativeImage.read")) what = "decoding an image";
  else if (has("Stitcher") || has("SpriteAtlas") || has("TextureAtlas")) what = "stitching textures into an atlas";
  else if (has("ReloadableResourceManager") || has("reloadResources") || has("SimpleReloadInstance") || has("ResourceReload")) what = "reloading resources";
  else if (has("glCompileShader") || has("glLinkProgram") || has("ShaderInstance")) what = "compiling shaders";
  else if (has("glfwSwapBuffers")) what = "swapping buffers (glfwSwapBuffers)";
  else if (has("glfwPollEvents")) what = "polling window events (glfwPollEvents)";
  else if (has("org.lwjgl.opengl") || has("org.lwjgl.vulkan")) what = "in an OpenGL/Vulkan call";
  else if (has("org.lwjgl.openal")) what = "in an OpenAL (sound) call";
  const skip = ["java.", "jdk.", "sun.", "net.minecraft", "com.mojang", "org.lwjgl", "org.spongepowered", "cpw.", "net.fabricmc", "net.neoforged",
    "net.minecraftforge", "com.google", "it.unimi", "io.netty", "org.apache", "app//", "java.base", "kotlin.", "scala."];
  let pkg = null;
  for (const raw of frames.slice(0, 12)) {
    let f = raw.trim().replace(/^at /, "");
    const slash = f.lastIndexOf("/");
    if (slash >= 0) f = f.slice(slash + 1);
    if (skip.some(x => f.startsWith(x)) || !f.includes(".")) continue;
    const parts = f.split(".");
    if (parts.length >= 4) { pkg = parts.slice(0, 3).join("."); break; }
  }
  if (!what && !pkg) return null;
  if (!pkg) return what;
  return what ? `${what}, with code from ${pkg} on the stack` : `running code from ${pkg}`;
}

function mainFrames(moments) {
  const lines = moments.split(/\r?\n/);
  let i = lines.findIndex(l => l.startsWith('"'));
  if (i < 0) return { head: null, frames: [] };
  const head = lines[i];
  const frames = [];
  for (i++; i < lines.length && lines[i].trim(); i++) if (lines[i].trim().startsWith("at ")) frames.push(lines[i].trim());
  return { head, frames };
}

const cap = (s) => s ? s[0].toUpperCase() + s.slice(1) : s;

/**
 * @param {{code:number, hsErr?:string, winEvent?:string, crashReport?:string, log?:string, timeline?:string, moments?:string}} i
 */
export function diagnose(i) {
  const facts = [], hints = [];
  const meaning = exitMeaning(i.code);
  facts.push({ k: "Exit code", v: meaning ? `${i.code} — ${meaning[1]}` : String(i.code) });

  const mod = faultingModule(i.hsErr, i.winEvent);
  const source = i.hsErr ? "Java's crash file (hs_err)" : "Windows' Application Error record";
  const owner = mod && !mod.java ? moduleOwner(mod.name) : null;
  if (mod) facts.push({ k: "Crashed in", v: `${mod.name} — ${mod.java ? "Java code compiled by the JVM" : (owner ? owner[1] : "a native library")} (named by ${source})` });

  const all = `${i.log || ""}\n${i.hsErr || ""}\n${i.crashReport || ""}`;
  const heapOom = all.includes("java.lang.OutOfMemoryError") || !!(i.timeline && i.timeline.includes("OutOfMemoryError"));
  const nativeOom = !!(i.hsErr && i.hsErr.includes("insufficient memory for the Java Runtime Environment")) || !!(meaning && meaning[0] === "native-oom");
  const vram = ["GL_OUT_OF_MEMORY", "VK_ERROR_OUT_OF_DEVICE_MEMORY"].find(x => all.includes(x));

  // With dev logging: what the main thread was running at the end.
  let doing = null;
  if (i.moments) {
    const { head, frames } = mainFrames(i.moments);
    doing = activity(frames);
    if (head) facts.push({ k: "Main thread", v: head.trim() });
    const first = i.moments.split(/\r?\n/)[0];
    if (first && first.startsWith("Taken")) facts.push({ k: "Last snapshot", v: first });
    if (frames.length) facts.push({ k: "Its stack", v: frames.slice(0, 8).join("\n") });
  }
  if (i.timeline) {
    const t = i.timeline.split(/\r?\n/);
    const endedCleanly = t.some(l => l.includes(" END "));
    const last = (pred) => { for (let k = t.length - 1; k >= 0; k--) if (pred(t[k])) return t[k]; return null; };
    const d = last(l => l.includes("DOING "));
    if (d) facts.push({ k: "Last activity", v: d.trim() });
    // A low-memory warning, or else the last reading unless the snapshot
    // (newer) already gave one.
    const mem = last(l => l.includes("LOW MEMORY")) || (i.moments ? null : last(l => l.includes(" MEM ")));
    if (mem) facts.push({ k: "Memory", v: mem.trim() });
    const u = t.find(l => l.includes("UNCAUGHT"));
    if (u) facts.push({ k: "Uncaught", v: u.trim() });
    facts.push({ k: "Java's shutdown", v: endedCleanly ? "ran (Java exited in an orderly way)" : "never ran (the process ended without Java shutting down)" });
  }
  const at = doing ? ` The main thread was ${doing}.` : "";

  let cause, title, explain;
  if (nativeOom) {
    const said = meaning && meaning[0] === "native-oom" ? meaning[1] : "Java's crash file says there was insufficient memory for the Java Runtime Environment to continue";
    [cause, title, explain] = ["native-memory", "Java could not get memory from the system", `${cap(said)}.${at}`];
  } else if (heapOom) {
    hints.push("Raise the instance's maximum memory (Settings or the instance's own settings).");
    [cause, title, explain] = ["heap-oom", "Minecraft ran out of the memory it was given", `An OutOfMemoryError was written to the log.${at}`];
  } else if (vram) {
    [cause, title, explain] = ["vram-oom", "The graphics driver reported running out of memory", `${vram} was written to the log.${at}`];
  } else if (mod && owner) {
    const [key, who] = owner;
    if (key.startsWith("gpu-") && key !== "gpu-generic") hints.push("Update the graphics driver from the GPU maker's site.");
    if (key === "overlay") hints.push("Turn the overlay off (or exclude Java from it) and try again.");
    [cause, title, explain] = ["module", `It crashed in ${who}`, `${cap(source)} names ${mod.name} as where it crashed.${at}`];
  } else if (mod && !mod.java) {
    [cause, title, explain] = ["module", `It crashed in ${mod.name}`, `${cap(source)} names ${mod.name} as where it crashed.${at}`];
  } else if (i.crashReport) {
    [cause, title, explain] = ["game", "Minecraft crashed", `The game wrote a crash report.${at}`];
  } else if (meaning) {
    const [key, m] = meaning;
    const t = ["access-violation", "segfault", "fail-fast", "heap-corruption", "stack-overflow", "illegal-instruction"].includes(key) ? "Native code crashed"
      : key === "killed" ? "The game was killed (SIGKILL)" : `The game ended with exit code ${i.code}`;
    [cause, title, explain] = ["exit", t, `Exit code ${i.code} — ${m}. Nothing that was written names what caused it.${at}`];
  } else {
    [cause, title, explain] = ["unknown", `The game ended with exit code ${i.code}`, `Nothing that was written says why.${at}`];
  }
  if (!i.timeline && cause !== "heap-oom" && cause !== "game") {
    hints.push("Turn on Dev logging (Settings → Developer → Minecraft) and reproduce it: the next crash will show what the game was running.");
  }
  return { cause, title, explain, hints, facts, devLogging: !!i.timeline };
}
