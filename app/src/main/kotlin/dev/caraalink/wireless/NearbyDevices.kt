package dev.caraalink.wireless

import dev.caraalink.nativebridge.NativeBridge
import org.json.JSONArray
import org.json.JSONObject

data class NearbyDevice(val name: String, val address: String, val isCar: Boolean)

data class RememberedCar(val name: String, val address: String)

sealed interface CarMatch {
    data class Found(val device: NearbyDevice) : CarMatch
    data class SameName(val device: NearbyDevice) : CarMatch
    object None : CarMatch
}

private fun peersToJson(peers: List<NearbyDevice>): String = JSONArray().apply {
    for (p in peers) {
        put(
            JSONObject().apply {
                put("name", p.name)
                put("address", p.address)
                put("is_car", p.isCar)
            },
        )
    }
}.toString()

private fun rememberedToJson(car: RememberedCar): String = JSONObject().apply {
    put("name", car.name)
    put("address", car.address)
}.toString()

private fun deviceFromJson(obj: JSONObject): NearbyDevice = NearbyDevice(
    name = obj.optString("name", ""),
    address = obj.optString("address", ""),
    isCar = obj.optBoolean("is_car", false),
)

/** By address only; a same-name device is just a suggestion, evaluated in Rust. */
fun findCar(peers: List<NearbyDevice>, car: RememberedCar): CarMatch {
    val raw = NativeBridge.findCarJson(peersToJson(peers), rememberedToJson(car)) ?: return CarMatch.None
    val obj = JSONObject(raw)
    return when (obj.optString("kind")) {
        "Found" -> obj.optJSONObject("device")?.let { CarMatch.Found(deviceFromJson(it)) } ?: CarMatch.None
        "SameName" -> obj.optJSONObject("device")?.let { CarMatch.SameName(deviceFromJson(it)) } ?: CarMatch.None
        else -> CarMatch.None
    }
}

/** WPS primary device type "category-OUI-sub": 7 is displays, 8 is multimedia devices. */
fun isCarType(primaryDeviceType: String?): Boolean = NativeBridge.isCarType(primaryDeviceType)

/** Remembered car first, then cars, then everything else, each by name. */
fun listOrder(peers: List<NearbyDevice>, remembered: RememberedCar?): List<NearbyDevice> {
    val arr = JSONArray(NativeBridge.listOrderJson(peersToJson(peers), remembered?.let(::rememberedToJson)))
    return (0 until arr.length()).map { deviceFromJson(arr.getJSONObject(it)) }
}
