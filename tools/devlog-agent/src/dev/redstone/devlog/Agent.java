package dev.redstone.devlog;

import java.io.File;
import java.io.FileOutputStream;
import java.io.OutputStreamWriter;
import java.io.PrintWriter;
import java.io.StringWriter;
import java.io.Writer;
import java.lang.instrument.Instrumentation;
import java.lang.management.BufferPoolMXBean;
import java.lang.management.GarbageCollectorMXBean;
import java.lang.management.ManagementFactory;
import java.lang.management.MemoryMXBean;
import java.lang.management.MemoryNotificationInfo;
import java.lang.management.MemoryPoolMXBean;
import java.lang.management.MemoryType;
import java.lang.management.MemoryUsage;
import java.nio.charset.Charset;
import java.text.SimpleDateFormat;
import java.util.ArrayList;
import java.util.Date;
import java.util.List;
import java.util.Map;

import javax.management.Notification;
import javax.management.NotificationEmitter;
import javax.management.NotificationListener;

/**
 * Redstone Launcher's dev logging: a Java agent that keeps a record of what
 * the game was doing, written as it goes, so that a crash that kills the
 * process outright -- a graphics driver faulting on a thread Java does not
 * own, which leaves no crash report and no hs_err file -- still leaves an
 * account of its last moments behind.
 *
 * Two files in the folder the launcher names:
 *
 *   timeline.log      appended and flushed line by line: the session's facts,
 *                     what the game's main thread was doing whenever that
 *                     changed, memory, low-memory warnings after a collection,
 *                     uncaught exceptions on any thread, and how it ended.
 *   last-moments.txt  every thread's stack, rewritten once a second, so the
 *                     newest complete copy is what each thread was doing at
 *                     most a second before the end.
 *
 * Nothing here may break the game: every step swallows its own failures.
 */
public final class Agent {
    private static final Charset UTF8 = Charset.forName("UTF-8");
    private static final long START = System.currentTimeMillis();
    private static final int MAX_TIMELINE = 4 * 1024 * 1024;
    private static File dir;
    private static Writer timeline;
    private static long written;
    private static volatile boolean ended;
    private static volatile long lastLow;

    public static void premain(String args, Instrumentation inst) { start(args); }
    public static void agentmain(String args, Instrumentation inst) { start(args); }

    private static void start(String args) {
        try {
            dir = new File(args == null || args.trim().isEmpty() ? "redstone-devlog" : args.trim());
            dir.mkdirs();
            timeline = new OutputStreamWriter(new FileOutputStream(new File(dir, "timeline.log"), true), UTF8);
            facts();
            watchMemory();
            catchUncaught();
            Runtime.getRuntime().addShutdownHook(new Thread(new Runnable() {
                public void run() { ended = true; line("END the JVM shut down normally (System.exit or the last window closed)"); snapshot(); }
            }, "redstone-devlog-exit"));
            Thread t = new Thread(new Runnable() { public void run() { sampler(); } }, "redstone-devlog");
            t.setDaemon(true);
            t.setPriority(Thread.MIN_PRIORITY);
            t.start();
        } catch (Throwable e) {
            System.err.println("[redstone-devlog] could not start: " + e);
        }
    }

    // ── The timeline ─────────────────────────────────────────────────────────

    private static synchronized void line(String s) {
        if (timeline == null) return;
        try {
            if (written > MAX_TIMELINE && !s.startsWith("END") && !s.startsWith("UNCAUGHT")) return;
            String out = String.format("%9.1fs  %s%n", (System.currentTimeMillis() - START) / 1000.0, s);
            timeline.write(out);
            timeline.flush();
            written += out.length();
        } catch (Throwable ignored) { }
    }

    private static void facts() {
        line("START " + new SimpleDateFormat("yyyy-MM-dd HH:mm:ss").format(new Date()));
        line("java " + prop("java.version") + " (" + prop("java.vendor") + ", " + prop("java.vm.name") + ")");
        line("os " + prop("os.name") + " " + prop("os.version") + " " + prop("os.arch") + ", " + Runtime.getRuntime().availableProcessors() + " cpus");
        line("heap max " + mb(Runtime.getRuntime().maxMemory()));
        try {
            List<String> in = ManagementFactory.getRuntimeMXBean().getInputArguments();
            StringBuilder b = new StringBuilder();
            for (String a : in) if (!a.startsWith("-javaagent")) b.append(a).append(' ');
            line("jvm args " + b.toString().trim());
        } catch (Throwable ignored) { }
    }

    private static String prop(String k) { String v = System.getProperty(k); return v == null ? "?" : v; }
    private static String mb(long b) { return b < 0 ? "?" : (b / (1024 * 1024)) + " MB"; }

    // ── Memory ───────────────────────────────────────────────────────────────

    /** Told when a heap pool is still over 90% full straight after a
     *  collection: the game is about to run out of memory, not just busy. */
    private static void watchMemory() {
        try {
            for (MemoryPoolMXBean p : ManagementFactory.getMemoryPoolMXBeans()) {
                if (p.getType() != MemoryType.HEAP || !p.isCollectionUsageThresholdSupported()) continue;
                long max = p.getUsage().getMax();
                if (max > 0) p.setCollectionUsageThreshold((long) (max * 0.9));
            }
            MemoryMXBean m = ManagementFactory.getMemoryMXBean();
            ((NotificationEmitter) m).addNotificationListener(new NotificationListener() {
                public void handleNotification(Notification n, Object h) {
                    if (!MemoryNotificationInfo.MEMORY_COLLECTION_THRESHOLD_EXCEEDED.equals(n.getType())) return;
                    long now = System.currentTimeMillis();
                    if (now - lastLow < 5000) return;
                    lastLow = now;
                    try {
                        MemoryNotificationInfo i = MemoryNotificationInfo.from((javax.management.openmbean.CompositeData) n.getUserData());
                        MemoryUsage u = i.getUsage();
                        line("LOW MEMORY after a collection: " + i.getPoolName() + " " + mb(u.getUsed()) + " of " + mb(u.getMax()) + " still in use");
                    } catch (Throwable ignored) { }
                }
            }, null, null);
        } catch (Throwable ignored) { }
    }

    private static String memory() {
        StringBuilder b = new StringBuilder();
        try {
            Runtime r = Runtime.getRuntime();
            long used = r.totalMemory() - r.freeMemory(), max = r.maxMemory();
            b.append("heap ").append(mb(used)).append('/').append(mb(max));
            if (max > 0) b.append(" (").append(used * 100 / max).append("%)");
            MemoryUsage nh = ManagementFactory.getMemoryMXBean().getNonHeapMemoryUsage();
            b.append(", non-heap ").append(mb(nh.getUsed()));
            for (BufferPoolMXBean p : ManagementFactory.getPlatformMXBeans(BufferPoolMXBean.class))
                if ("direct".equals(p.getName())) b.append(", direct buffers ").append(mb(p.getMemoryUsed()));
        } catch (Throwable ignored) { }
        return b.toString();
    }

    private static long gcMillis() {
        long t = 0;
        try { for (GarbageCollectorMXBean g : ManagementFactory.getGarbageCollectorMXBeans()) t += Math.max(0, g.getCollectionTime()); }
        catch (Throwable ignored) { }
        return t;
    }

    // ── Uncaught exceptions ──────────────────────────────────────────────────

    private static void catchUncaught() {
        final Thread.UncaughtExceptionHandler before = Thread.getDefaultUncaughtExceptionHandler();
        Thread.setDefaultUncaughtExceptionHandler(new Thread.UncaughtExceptionHandler() {
            public void uncaughtException(Thread t, Throwable e) {
                try {
                    StringWriter w = new StringWriter();
                    e.printStackTrace(new PrintWriter(w));
                    line("UNCAUGHT on thread \"" + t.getName() + "\": " + w.toString().trim().replace("\n", "\n            "));
                } catch (Throwable ignored) { }
                if (before != null) before.uncaughtException(t, e);
                else { System.err.print("Exception in thread \"" + t.getName() + "\" "); e.printStackTrace(); }
            }
        });
    }

    // ── What the game is doing ───────────────────────────────────────────────

    /** The game's own main thread: "Render thread" since 1.15, before that
     *  "Client thread", and "main" for anything else (a server, a tool). */
    private static Thread mainThread(Map<Thread, StackTraceElement[]> all) {
        Thread best = null;
        int rank = 0;
        for (Thread t : all.keySet()) {
            String n = t.getName();
            int r = "Render thread".equals(n) ? 3 : "Client thread".equals(n) ? 2 : "main".equals(n) || "Server thread".equals(n) ? 1 : 0;
            if (r > rank) { rank = r; best = t; }
        }
        return best;
    }

    /** The few frames that say what a thread is busy with: its top frames,
     *  skipping the JDK's own plumbing so the game's (or LWJGL's) show. */
    private static String doing(StackTraceElement[] st) {
        StringBuilder b = new StringBuilder();
        int shown = 0;
        for (StackTraceElement e : st) {
            String c = e.getClassName();
            if (shown == 0 && (c.startsWith("java.") || c.startsWith("jdk.") || c.startsWith("sun.")) && st.length > 1) continue;
            if (shown > 0) b.append(" < ");
            b.append(c.substring(c.lastIndexOf('.') + 1)).append('.').append(e.getMethodName());
            if (++shown == 3) break;
        }
        return shown == 0 ? (st.length > 0 ? st[0].toString() : "(no stack)") : b.toString();
    }

    private static void sampler() {
        String lastDoing = null;
        long lastMem = 0, lastGc = gcMillis(), lastTick = System.currentTimeMillis();
        while (!ended) {
            try { Thread.sleep(1000); } catch (InterruptedException e) { return; }
            try {
                Map<Thread, StackTraceElement[]> all = Thread.getAllStackTraces();
                Thread main = mainThread(all);
                long now = System.currentTimeMillis();
                if (main != null) {
                    String d = main.getName() + ": " + doing(all.get(main));
                    if (!d.equals(lastDoing)) { line("DOING " + d); lastDoing = d; }
                }
                long gc = gcMillis();
                // A second in which most of the time went on collecting garbage:
                // the heap is too small for what is being loaded.
                if (gc - lastGc > 500) line("GC " + (gc - lastGc) + " ms of the last " + (now - lastTick) + " ms spent collecting garbage; " + memory());
                lastGc = gc;
                lastTick = now;
                if (now - lastMem >= 10000) { line("MEM " + memory()); lastMem = now; }
                write(all, main);
            } catch (Throwable ignored) { }
        }
    }

    private static void snapshot() {
        try { Map<Thread, StackTraceElement[]> all = Thread.getAllStackTraces(); write(all, mainThread(all)); } catch (Throwable ignored) { }
    }

    /** Every thread's stack, the main thread first, written beside the file
     *  and moved over it so a crash mid-write leaves the previous copy. */
    private static synchronized void write(Map<Thread, StackTraceElement[]> all, Thread main) throws Exception {
        StringBuilder b = new StringBuilder();
        b.append("Taken ").append(String.format("%.1f", (System.currentTimeMillis() - START) / 1000.0)).append("s into the session; ").append(memory()).append("\n\n");
        List<Thread> order = new ArrayList<Thread>(all.keySet());
        if (main != null) { order.remove(main); order.add(0, main); }
        for (Thread t : order) {
            StackTraceElement[] st = all.get(t);
            if (st == null || t.getName().startsWith("redstone-devlog")) continue;
            b.append('"').append(t.getName()).append("\" ").append(t.getState()).append(t.isDaemon() ? " daemon" : "").append('\n');
            int n = Math.min(st.length, t == main ? 80 : 30);
            for (int i = 0; i < n; i++) b.append("    at ").append(st[i]).append('\n');
            if (st.length > n) b.append("    ... ").append(st.length - n).append(" more\n");
            b.append('\n');
        }
        File tmp = new File(dir, "last-moments.tmp"), out = new File(dir, "last-moments.txt");
        FileOutputStream f = new FileOutputStream(tmp);
        try { f.write(b.toString().getBytes(UTF8)); } finally { f.close(); }
        if (!tmp.renameTo(out)) { out.delete(); tmp.renameTo(out); }
    }
}
