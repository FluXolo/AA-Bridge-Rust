package dev.caraalink.settings

import android.content.Context
import dev.caraalink.nativebridge.NativeBridge
import org.json.JSONObject

/**
 * Named snapshots of per-car video/AA settings, serialized and parsed via Rust `bridge-core`.
 */
object CarProfiles {
    private const val PREFS_FILE = "car_profiles"

    private fun store(context: Context) = context.getSharedPreferences(PREFS_FILE, Context.MODE_PRIVATE)
    private fun logger(context: Context) = dev.caraalink.diagnostics.DiagnosticLogger(context, "car-profiles")

    fun listProfiles(context: Context): List<String> =
        store(context).all.keys.sorted()

    fun saveProfile(context: Context, name: String) {
        if (name.isBlank()) return
        val defaults = PreferenceManagerCompat.default(context)
        val rawMap = JSONObject()
        for ((k, v) in defaults.all) {
            when (v) {
                is Boolean -> rawMap.put(k, v)
                is String -> rawMap.put(k, v)
                null -> {}
                else -> rawMap.put(k, v.toString())
            }
        }
        val snapshot = NativeBridge.carProfilesSnapshotFromJson(rawMap.toString()) ?: return
        store(context).edit().putString(name.trim(), snapshot).apply()
        logger(context).log("saved profile '${name.trim()}': $snapshot")
    }

    /** Returns false if [name] isn't a saved profile. */
    fun loadProfile(context: Context, name: String): Boolean {
        val json = store(context).getString(name, null) ?: return false
        val parsed = NativeBridge.carProfilesParseSnapshot(json) ?: return false
        val snapshot = JSONObject(parsed)
        val defaults = PreferenceManagerCompat.default(context)
        val editor = defaults.edit()
        val keys = snapshot.keys()
        while (keys.hasNext()) {
            val key = keys.next()
            when (val value = snapshot.get(key)) {
                is Boolean -> editor.putBoolean(key, value)
                else -> editor.putString(key, value.toString())
            }
        }
        editor.apply()
        logger(context).log("loaded profile '$name': $snapshot")
        return true
    }

    fun deleteProfile(context: Context, name: String) {
        store(context).edit().remove(name).apply()
        logger(context).log("deleted profile '$name'")
    }
}

private object PreferenceManagerCompat {
    fun default(context: Context) = androidx.preference.PreferenceManager.getDefaultSharedPreferences(context)
}
