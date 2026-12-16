package dev.caraalink.settings

import android.content.Context
import dev.caraalink.nativebridge.NativeBridge
import org.json.JSONObject

/**
 * Named snapshots of per-car video/AA settings, serialized and parsed via Rust `bridge-core`.
 */
object CarProfiles {
    private const val PREFS_FILE = "car_profiles"
    private const val ALIAS_FILE = "car_aliases"
    private const val BINDINGS_FILE = "car_profile_bindings"

    private fun store(context: Context) = context.getSharedPreferences(PREFS_FILE, Context.MODE_PRIVATE)
    private fun aliases(context: Context) = context.getSharedPreferences(ALIAS_FILE, Context.MODE_PRIVATE)
    private fun bindings(context: Context) = context.getSharedPreferences(BINDINGS_FILE, Context.MODE_PRIVATE)
    private fun logger(context: Context) = dev.caraalink.diagnostics.DiagnosticLogger(context, "car-profiles")

    fun getCarAlias(context: Context, carId: String): String? =
        aliases(context).getString(carId, null)?.trim()?.takeIf { it.isNotEmpty() }

    fun setCarAlias(context: Context, carId: String, alias: String) {
        val clean = alias.trim()
        aliases(context).edit().apply {
            if (clean.isEmpty()) remove(carId) else putString(carId, clean)
        }.apply()
    }

    fun listCarAliases(context: Context): Map<String, String> =
        aliases(context).all.mapNotNull { (k, v) ->
            val s = v?.toString()?.trim()
            if (!s.isNullOrEmpty()) k to s else null
        }.toMap()

    fun resolveDisplayName(
        context: Context,
        carId: String?,
        brand: String?,
        model: String?,
        fallback: String?,
    ): String? {
        if (!carId.isNullOrBlank()) {
            getCarAlias(context, carId)?.let { return it }
        }
        val b = brand?.trim()?.takeIf { it.isNotEmpty() }
        val m = model?.trim()?.takeIf { it.isNotEmpty() }
        val combined = when {
            b != null && m != null -> if (m.lowercase().startsWith(b.lowercase())) m else "$b $m"
            m != null -> m
            b != null -> b
            else -> null
        }
        return combined ?: fallback?.trim()?.takeIf { it.isNotEmpty() }
    }

    fun bindProfileToCar(context: Context, carId: String, profileName: String?) {
        bindings(context).edit().apply {
            if (profileName.isNullOrBlank()) remove(carId) else putString(carId, profileName.trim())
        }.apply()
    }

    fun profileForCar(context: Context, carId: String): String? =
        bindings(context).getString(carId, null)?.takeIf { it.isNotBlank() }

    fun autoApplyForCar(context: Context, carId: String?, displayName: String?): String? {
        val available = listProfiles(context)
        if (available.isEmpty()) return null
        val bound = carId?.let { profileForCar(context, it) }
        val target = bound?.takeIf { available.contains(it) }
            ?: available.firstOrNull { name ->
                (!displayName.isNullOrBlank() && name.equals(displayName, ignoreCase = true)) ||
                    (!carId.isNullOrBlank() && name.equals(carId, ignoreCase = true))
            }
            ?: return null
        return if (loadProfile(context, target)) target else null
    }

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
