//! What made a game die -- only as far as something the game, Java or the
//! system wrote actually says. Nothing here guesses a cause:
//!
//! - an exit code gets its documented name (STATUS_ACCESS_VIOLATION, SIGKILL)
//!   and nothing more: a number does not say WHY;
//! - a module is blamed only when Java's hs_err file ("Problematic frame") or
//!   Windows' Application Error record ("Faulting module name") names it;
//! - memory is blamed only when an OutOfMemoryError, Java's own "insufficient
//!   memory" or a driver's out-of-memory error was written down;
//! - with dev logging, what the game's main thread was running, read off the
//!   Java agent's stack snapshot (tools/devlog-agent).
//!
//! Pure: every input is text the caller already read, so it is tested on
//! samples without a game. The Electron edition has the same logic in
//! backend/crashdiag.js; keep the two in step.

use serde_json::{json, Value};

/// An exit code's documented name. Windows codes arrive signed or unsigned
/// depending on who printed them; on Linux and macOS a process ended by a
/// signal reads as 128 + the signal (launch::exit_code).
pub fn exit_meaning(code: i32) -> Option<(&'static str, String)> {
    let named = |k: &'static str, n: &str, what: &str| Some((k, format!("{n} (0x{:08X}): {what}", code as u32)));
    match code as u32 {
        0xC000_0005 => return named("access-violation", "STATUS_ACCESS_VIOLATION", "native code read or wrote memory it had no access to"),
        0xC000_0409 => return named("fail-fast", "STATUS_STACK_BUFFER_OVERRUN", "native code ended the process with a fail-fast"),
        0xC000_00FD => return named("stack-overflow", "STATUS_STACK_OVERFLOW", "native code ran out of stack"),
        0xC000_0374 => return named("heap-corruption", "STATUS_HEAP_CORRUPTION", "Windows found the process's native heap corrupted"),
        0xC000_001D => return named("illegal-instruction", "STATUS_ILLEGAL_INSTRUCTION", "the processor met an instruction it does not have"),
        0xC000_0017 => return named("native-oom", "STATUS_NO_MEMORY", "Windows could not give the process memory"),
        0xC000_012D => return named("native-oom", "STATUS_COMMITMENT_LIMIT", "the system's memory commit limit was reached"),
        _ => {}
    }
    let sig = match code {
        129 => "SIGHUP", 130 => "SIGINT", 131 => "SIGQUIT", 132 => "SIGILL", 133 => "SIGTRAP", 134 => "SIGABRT",
        135 => "SIGBUS", 136 => "SIGFPE", 137 => "SIGKILL", 139 => "SIGSEGV", 143 => "SIGTERM",
        _ => return None,
    };
    let key = match sig { "SIGSEGV" | "SIGBUS" => "segfault", "SIGKILL" => "killed", "SIGABRT" => "abort", _ => "signal" };
    Some((key, format!("ended by signal {sig} ({code} = 128 + {})", code - 128)))
}

/// The module named as the place of a native crash, in Java's hs_err file
/// ("Problematic frame: C [atio6axx.dll+0x1a2b]") or Windows' Application
/// Error event ("Faulting module name: atio6axx.dll").
pub fn faulting_module(hs_err: Option<&str>, win_event: Option<&str>) -> Option<(String, bool)> {
    if let Some(h) = hs_err {
        let lines: Vec<&str> = h.lines().collect();
        if let Some(i) = lines.iter().position(|l| l.contains("Problematic frame:")) {
            if let Some(next) = lines.get(i + 1) {
                let re = regex::Regex::new(r"#\s+([CJjVv])\s+\[([^+\]\s]+)").unwrap();
                if let Some(c) = re.captures(next) {
                    // J/j: compiled or interpreted Java code, not a native library.
                    let java = matches!(&c[1], "J" | "j");
                    return Some((c[2].to_string(), java));
                }
                let re = regex::Regex::new(r"#\s+[Jj]\s+\S+\s+(\S+)").unwrap();
                if let Some(c) = re.captures(next) { return Some((c[1].to_string(), true)); }
            }
        }
    }
    let re = regex::Regex::new(r"(?im)^\s*Faulting module name:\s*([^,\r\n]+)").unwrap();
    win_event.and_then(|e| re.captures(e)).map(|c| (c[1].trim().to_string(), false))
}

/// Whose file a native module is, by its name. Identity only.
pub fn module_owner(m: &str) -> Option<(&'static str, &'static str)> {
    let l = m.to_lowercase();
    let has = |xs: &[&str]| xs.iter().any(|x| l.contains(x));
    Some(if has(&["atio6axx", "atioglxx", "atig6pxx", "atiumd", "amdxc", "amdvlk", "aticfx", "amdihk"]) {
        ("gpu-amd", "the AMD graphics driver")
    } else if has(&["nvoglv", "nvwgf2", "nvd3dum", "nvcuda", "libnvidia"]) {
        ("gpu-nvidia", "the NVIDIA graphics driver")
    } else if has(&["ig9icd", "ig7icd", "ig75icd", "ig8icd", "igxelpicd", "igd10", "igdumd", "igc64", "igvk"]) {
        ("gpu-intel", "the Intel graphics driver")
    } else if has(&["radeonsi_dri", "iris_dri", "i965_dri", "nouveau_dri", "swrast_dri", "libgallium", "libglx_mesa", "zink_dri", "crocus_dri"]) {
        ("gpu-mesa", "the Mesa graphics driver")
    } else if has(&["opengl32"]) {
        ("gpu-generic", "Windows' OpenGL library (opengl32.dll)")
    } else if has(&["rtsshooks"]) {
        ("overlay", "the RivaTuner Statistics Server overlay")
    } else if has(&["gameoverlayrenderer"]) {
        ("overlay", "the Steam overlay")
    } else if has(&["discordhook"]) {
        ("overlay", "the Discord overlay")
    } else if has(&["graphics-hook"]) {
        ("overlay", "OBS's game capture")
    } else if has(&["nvspcap"]) {
        ("overlay", "NVIDIA's ShadowPlay capture")
    } else if has(&["lwjgl", "glfw"]) {
        ("lwjgl", "LWJGL/GLFW, the game's window and OpenGL bindings")
    } else if has(&["openal", "soft_oal"]) {
        ("audio", "OpenAL, the game's audio library")
    } else if has(&["jvm.dll", "libjvm"]) {
        ("jvm", "the Java VM itself")
    } else if has(&["ntdll"]) {
        ("ntdll", "ntdll.dll, Windows' core library")
    } else if has(&["kernelbase"]) {
        ("kernelbase", "KernelBase.dll, a Windows library")
    } else {
        return None;
    })
}

/// What a stack shows the thread running, in words: the calls themselves
/// (LWJGL and the JDK are never obfuscated), plus the package on top of the
/// stack when it is not the game's or a library's.
pub fn activity(frames: &[String]) -> Option<String> {
    let joined = frames.join("\n");
    let has = |x: &str| joined.contains(x);
    let what = if has("glTexImage") || has("glTexSubImage") || has("TextureUtil") || has("NativeImage._upload") || has("NativeImage.upload") {
        "uploading a texture to the graphics card"
    } else if has("stbi_load") || has("STBImage") || has("NativeImage.read") {
        "decoding an image"
    } else if has("Stitcher") || has("SpriteAtlas") || has("TextureAtlas") {
        "stitching textures into an atlas"
    } else if has("ReloadableResourceManager") || has("reloadResources") || has("SimpleReloadInstance") || has("ResourceReload") {
        "reloading resources"
    } else if has("glCompileShader") || has("glLinkProgram") || has("ShaderInstance") {
        "compiling shaders"
    } else if has("glfwSwapBuffers") {
        "swapping buffers (glfwSwapBuffers)"
    } else if has("glfwPollEvents") {
        "polling window events (glfwPollEvents)"
    } else if has("org.lwjgl.opengl") || has("org.lwjgl.vulkan") {
        "in an OpenGL/Vulkan call"
    } else if has("org.lwjgl.openal") {
        "in an OpenAL (sound) call"
    } else {
        ""
    };
    let skip = ["java.", "jdk.", "sun.", "net.minecraft", "com.mojang", "org.lwjgl", "org.spongepowered", "cpw.", "net.fabricmc", "net.neoforged",
        "net.minecraftforge", "com.google", "it.unimi", "io.netty", "org.apache", "app//", "java.base", "kotlin.", "scala."];
    let pkg = frames.iter().take(12).filter_map(|f| {
        let f = f.trim().trim_start_matches("at ");
        let f = f.rsplit_once('/').map(|x| x.1).unwrap_or(f);
        if skip.iter().any(|s| f.starts_with(s)) || !f.contains('.') { return None; }
        let parts: Vec<&str> = f.split('.').collect();
        (parts.len() >= 4).then(|| parts[..3].join("."))
    }).next();
    match (what.is_empty(), pkg) {
        (true, None) => None,
        (false, None) => Some(what.to_string()),
        (true, Some(p)) => Some(format!("running code from {p}")),
        (false, Some(p)) => Some(format!("{what}, with code from {p} on the stack")),
    }
}

/// The main thread's frames in the agent's last-moments file (it writes that
/// thread first).
fn main_frames(moments: &str) -> (Option<String>, Vec<String>) {
    let mut lines = moments.lines().skip_while(|l| !l.starts_with('"'));
    let head = lines.next().map(|l| l.to_string());
    let frames = lines.take_while(|l| !l.trim().is_empty()).filter(|l| l.trim_start().starts_with("at ")).map(|l| l.trim().to_string()).collect();
    (head, frames)
}

/// The whole diagnosis, for the crash window.
pub struct Inputs<'a> {
    pub code: i32,
    pub hs_err: Option<&'a str>,
    pub win_event: Option<&'a str>,
    pub crash_report: Option<&'a str>,
    pub log: &'a str,
    pub timeline: Option<&'a str>,
    pub moments: Option<&'a str>,
}

pub fn diagnose(i: &Inputs) -> Value {
    let mut facts: Vec<Value> = vec![];
    let mut hints: Vec<&str> = vec![];
    let meaning = exit_meaning(i.code);
    facts.push(json!({ "k": "Exit code", "v": match &meaning { Some((_, m)) => format!("{} — {m}", i.code), None => i.code.to_string() } }));

    let module = faulting_module(i.hs_err, i.win_event);
    let source = if i.hs_err.is_some() { "Java's crash file (hs_err)" } else { "Windows' Application Error record" };
    let owner = module.as_ref().filter(|m| !m.1).and_then(|m| module_owner(&m.0));
    if let Some((m, java)) = &module {
        let who = if *java { "Java code compiled by the JVM".to_string() } else { owner.map(|o| o.1.to_string()).unwrap_or_else(|| "a native library".into()) };
        facts.push(json!({ "k": "Crashed in", "v": format!("{m} — {who} (named by {source})") }));
    }

    let all = format!("{}\n{}\n{}", i.log, i.hs_err.unwrap_or(""), i.crash_report.unwrap_or(""));
    let heap_oom = all.contains("java.lang.OutOfMemoryError") || i.timeline.map(|t| t.contains("OutOfMemoryError")).unwrap_or(false);
    let native_oom = i.hs_err.map(|h| h.contains("insufficient memory for the Java Runtime Environment")).unwrap_or(false)
        || matches!(meaning, Some(("native-oom", _)));
    let vram = ["GL_OUT_OF_MEMORY", "VK_ERROR_OUT_OF_DEVICE_MEMORY"].into_iter().find(|x| all.contains(x));

    // With dev logging: what the main thread was running at the end.
    let mut doing: Option<String> = None;
    if let Some(m) = i.moments {
        let (head, frames) = main_frames(m);
        doing = activity(&frames);
        if let Some(h) = head { facts.push(json!({ "k": "Main thread", "v": h.trim() })); }
        if let Some(first) = m.lines().next().filter(|l| l.starts_with("Taken")) { facts.push(json!({ "k": "Last snapshot", "v": first })); }
        if !frames.is_empty() { facts.push(json!({ "k": "Its stack", "v": frames.iter().take(8).cloned().collect::<Vec<_>>().join("\n") })); }
    }
    if let Some(t) = i.timeline {
        let ended_cleanly = t.lines().any(|l| l.contains(" END "));
        if let Some(l) = t.lines().rev().find(|l| l.contains("DOING ")) { facts.push(json!({ "k": "Last activity", "v": l.trim() })); }
        // A low-memory warning, or else the last reading unless the snapshot
        // (newer) already gave one.
        let mem = t.lines().rev().find(|l| l.contains("LOW MEMORY")).or_else(|| if i.moments.is_some() { None } else { t.lines().rev().find(|l| l.contains(" MEM ")) });
        if let Some(l) = mem { facts.push(json!({ "k": "Memory", "v": l.trim() })); }
        if let Some(l) = t.lines().find(|l| l.contains("UNCAUGHT")) { facts.push(json!({ "k": "Uncaught", "v": l.trim() })); }
        facts.push(json!({ "k": "Java's shutdown", "v": if ended_cleanly { "ran (Java exited in an orderly way)" } else { "never ran (the process ended without Java shutting down)" } }));
    }
    let at = doing.as_deref().map(|d| format!(" The main thread was {d}.")).unwrap_or_default();

    let (cause, title, explain): (&str, String, String) = if native_oom {
        let said = if matches!(meaning, Some(("native-oom", _))) { meaning.as_ref().unwrap().1.clone() } else { "Java's crash file says there was insufficient memory for the Java Runtime Environment to continue".into() };
        ("native-memory", "Java could not get memory from the system".into(), format!("{}.{at}", cap(&said)))
    } else if heap_oom {
        hints.push("Raise the instance's maximum memory (Settings or the instance's own settings).");
        ("heap-oom", "Minecraft ran out of the memory it was given".into(), format!("An OutOfMemoryError was written to the log.{at}"))
    } else if let Some(v) = vram {
        ("vram-oom", "The graphics driver reported running out of memory".into(), format!("{v} was written to the log.{at}"))
    } else if let (Some((m, _)), Some((key, who))) = (&module, owner) {
        if key.starts_with("gpu-") && key != "gpu-generic" { hints.push("Update the graphics driver from the GPU maker's site."); }
        if key == "overlay" { hints.push("Turn the overlay off (or exclude Java from it) and try again."); }
        ("module", format!("It crashed in {who}"), format!("{} names {m} as where it crashed.{at}", cap(source)))
    } else if let Some((m, false)) = &module {
        ("module", format!("It crashed in {m}"), format!("{} names {m} as where it crashed.{at}", cap(source)))
    } else if i.crash_report.is_some() {
        ("game", "Minecraft crashed".into(), format!("The game wrote a crash report.{at}"))
    } else if let Some((key, m)) = &meaning {
        let title = match *key {
            "access-violation" | "segfault" | "fail-fast" | "heap-corruption" | "stack-overflow" | "illegal-instruction" => "Native code crashed".to_string(),
            "killed" => "The game was killed (SIGKILL)".into(),
            _ => format!("The game ended with exit code {}", i.code),
        };
        ("exit", title, format!("Exit code {} — {m}. Nothing that was written names what caused it.{at}", i.code))
    } else {
        ("unknown", format!("The game ended with exit code {}", i.code), format!("Nothing that was written says why.{at}"))
    };
    if i.timeline.is_none() && !matches!(cause, "heap-oom" | "game") {
        hints.push("Turn on Dev logging (Settings → Developer → Minecraft) and reproduce it: the next crash will show what the game was running.");
    }
    json!({ "cause": cause, "title": title, "explain": explain, "hints": hints, "facts": facts, "devLogging": i.timeline.is_some() })
}

fn cap(s: &str) -> String { let mut c = s.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() }

#[cfg(test)]
mod tests {
    use super::*;

    fn inp(code: i32) -> Inputs<'static> { Inputs { code, hs_err: None, win_event: None, crash_report: None, log: "", timeline: None, moments: None } }

    #[test]
    fn decodes_the_common_windows_code_either_way() {
        assert_eq!(exit_meaning(-1073741819).unwrap().0, "access-violation");
        assert_eq!(exit_meaning(3221225477u32 as i32).unwrap().0, "access-violation");
        assert!(exit_meaning(-805306369).is_none(), "no documented name, so nothing is said");
        assert!(exit_meaning(1).is_none());
        assert_eq!(exit_meaning(137).unwrap().0, "killed");
        assert!(exit_meaning(42).is_none());
    }

    #[test]
    fn names_the_driver_from_hs_err_and_from_windows() {
        let hs = "# A fatal error has been detected\n#\n# Problematic frame:\n# C  [atio6axx.dll+0x1a2b3c]\n#";
        assert_eq!(faulting_module(Some(hs), None).unwrap(), ("atio6axx.dll".to_string(), false));
        let vm = "# Problematic frame:\n# V  [libjvm.so+0xfd8a84]  Unsafe_PutLong+0xa4\n";
        assert!(diagnose(&Inputs { hs_err: Some(vm), ..inp(134) })["title"].as_str().unwrap().contains("Java VM"));
        let ev = "Faulting application name: javaw.exe, version: 21.0.1.0\nFaulting module name: nvoglv64.dll, version: 31.0.15.5222\n";
        assert_eq!(faulting_module(None, Some(ev)).unwrap().0, "nvoglv64.dll");
        let d = diagnose(&Inputs { win_event: Some(ev), ..inp(-1073741819) });
        assert_eq!(d["cause"], "module");
        assert!(d["title"].as_str().unwrap().contains("NVIDIA"));
    }

    #[test]
    fn dev_logging_says_what_it_was_doing() {
        let moments = "Taken 41.0s into the session; heap 3900 MB/4096 MB (95%)\n\n\"Render thread\" RUNNABLE\n    at org.lwjgl.opengl.GL11C.nglTexSubImage2D(Native Method)\n    at org.lwjgl.opengl.GL11C.glTexSubImage2D(GL11C.java:1)\n    at com.mojang.blaze3d.platform.NativeImage._upload(NativeImage.java:1)\n\n\"Worker\" WAITING\n";
        let timeline = "  1.0s  START\n 40.0s  DOING Render thread: GL11C.nglTexSubImage2D < GL11C.glTexSubImage2D < NativeImage._upload\n 40.0s  MEM heap 3900 MB/4096 MB (95%)\n";
        let d = diagnose(&Inputs { timeline: Some(timeline), moments: Some(moments), ..inp(-1073741819) });
        assert_eq!(d["cause"], "exit");
        assert!(d["explain"].as_str().unwrap().contains("uploading a texture"), "{d}");
        assert!(d["facts"].to_string().contains("never ran"));
    }

    #[test]
    fn memory_wins_over_the_module() {
        let hs = "# There is insufficient memory for the Java Runtime Environment to continue.\n# Native memory allocation (mmap) failed to map 123 bytes\n";
        assert_eq!(diagnose(&Inputs { hs_err: Some(hs), ..inp(1) })["cause"], "native-memory");
        assert_eq!(diagnose(&Inputs { log: "java.lang.OutOfMemoryError: Java heap space", ..inp(-1) })["cause"], "heap-oom");
    }

    #[test]
    fn names_a_mod_on_top_of_the_stack() {
        let f = vec!["at me.jellysquid.mods.sodium.client.render.Foo.bar(Foo.java:1)".to_string(), "at net.minecraft.client.Minecraft.run(Minecraft.java:1)".into()];
        assert_eq!(activity(&f).unwrap(), "running code from me.jellysquid.mods");
    }
}
