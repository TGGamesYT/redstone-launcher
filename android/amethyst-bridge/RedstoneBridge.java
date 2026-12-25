package net.kdt.pojavlaunch;

import android.util.Log;
import java.io.File;
import org.json.JSONObject;

/**
 * Added to Amethyst by Redstone Launcher's build (scripts/fetch-amethyst.mjs),
 * and called at the end of Tools.initStorageConstants.
 *
 * Amethyst runs the game in its own process, which works its folders out
 * afresh. Redstone Launcher keeps each instance in its own folder (with its
 * own versions and libraries) and the assets shared, as on the desktop; the
 * launcher writes where they are for this launch to redstone-launch.json in
 * the app's data folder, and this points Amethyst there in every process.
 */
public final class RedstoneBridge {
    private RedstoneBridge() {}

    public static void apply() {
        try {
            File f = new File(Tools.DIR_DATA, "redstone-launch.json");
            if (!f.exists()) return;
            JSONObject o = new JSONObject(Tools.read(f));
            String home = o.getString("dataDir");
            String game = o.getString("gameDir");
            Tools.DIR_GAME_HOME = home;
            Tools.DIR_GAME_NEW = game;
            Tools.DIR_HOME_VERSION = game + "/versions";
            Tools.DIR_HOME_LIBRARY = game + "/libraries";
            Tools.DIR_HOME_CRASH = game + "/crash-reports";
            Tools.ASSETS_PATH = o.getString("assetsDir");
            Tools.OBSOLETE_RESOURCES_PATH = game + "/resources";
            Tools.GAME_PROFILES_FILE = game + "/launcher_profiles.json";
            Tools.CTRLMAP_PATH = home + "/controlmap";
            Tools.CTRLDEF_FILE = Tools.CTRLMAP_PATH + "/default.json";
        } catch (Throwable t) {
            Log.e("RedstoneBridge", "Could not read the launch folders", t);
        }
    }
}
