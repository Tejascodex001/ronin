package ronin.phone

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import org.json.JSONObject
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.security.KeyStore
import java.security.MessageDigest
import java.security.SecureRandom
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.Mac as Hmac
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec

/** The computer this phone belongs to: where it is, and the key it gave us. */
data class Mac(val at: String, val key: String, val name: String)

/** The way to the Mac. Everything goes straight there, over Tailscale. */
object Link {
    /** Only addresses Tailscale gives out, so nobody can point the app somewhere else. The computer the app is developed on counts too, in test builds. */
    fun allowed(at: String): Boolean {
        val m = Regex("""(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3}):(\d{2,5})""").matchEntire(at) ?: return false
        val n = m.groupValues.drop(1).map { it.toInt() }
        if (n.take(4).any { it > 255 } || n[4] !in 1..65535) return false
        return n[0] == 100 && n[1] in 64..127 || BuildConfig.DEBUG && at.startsWith("127.0.0.1:")
    }

    // MARK: talking
    class Refused(val code: Int, message: String) : IOException(message)
    private fun open(at: String, path: String, key: String?, wait: Int): HttpURLConnection {
        if (!allowed(at)) throw IOException("That isn't a Tailscale address.")
        return (URL("http://$at$path").openConnection() as HttpURLConnection).apply {
            connectTimeout = 8000; readTimeout = wait; instanceFollowRedirects = false; useCaches = false
            if (key != null) setRequestProperty("Authorization", "Bearer $key")
        }
    }
    fun post(at: String, path: String, body: JSONObject, key: String? = null): JSONObject {
        val c = open(at, path, key, 12000)
        try {
            c.requestMethod = "POST"; c.doOutput = true; c.outputStream.use { it.write(body.toString().toByteArray()) }
            val ok = c.responseCode == 200; val j = JSONObject((if (ok) c.inputStream else c.errorStream ?: throw IOException("No answer.")).bufferedReader().readText())
            if (!ok) throw Refused(c.responseCode, j.optString("error", "The Mac said no.")); return j
        } finally { c.disconnect() }
    }
    /** Follows the Mac until `each` says it is enough, or the line breaks. */
    fun follow(m: Mac, each: (JSONObject) -> Boolean) {
        val c = open(m.at, "/events", m.key, 45000)
        try {
            if (c.responseCode != 200) throw Refused(c.responseCode, "Not connected any more.")
            c.inputStream.bufferedReader().use { r -> while (true) { val l = r.readLine() ?: throw IOException("The line ended."); if (l.isNotBlank() && !each(JSONObject(l))) return } }
        } finally { c.disconnect() }
    }

    // MARK: who is who
    fun pair(at: String, code: String, name: String): Mac { val j = post(at, "/pair", JSONObject().put("code", code).put("name", name)); return Mac(at, j.getString("key"), j.optString("mac", "Mac")) }
    /** Whether this really is our Mac. It has to prove that it knows our key before we send that key. */
    fun real(m: Mac): Boolean {
        val nonce = hex(ByteArray(24).also { SecureRandom().nextBytes(it) }); val (id, secret) = m.key.split(".", limit = 2)
        val said = post(m.at, "/hello", JSONObject().put("id", id).put("nonce", nonce)).optString("proof")
        val h = Hmac.getInstance("HmacSHA256").apply { init(SecretKeySpec(MessageDigest.getInstance("SHA-256").digest(secret.toByteArray()), "HmacSHA256")) }
        return MessageDigest.isEqual(hex(h.doFinal("$nonce|${m.at}".toByteArray())).toByteArray(), said.toByteArray())
    }
    private fun hex(b: ByteArray) = b.joinToString("") { "%02x".format(it) }

    // MARK: the key, locked with one that never leaves the phone's own key store
    private const val NAME = "ronin"
    private fun lock(): SecretKey {
        val s = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }; (s.getKey(NAME, null) as? SecretKey)?.let { return it }
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").apply {
            init(KeyGenParameterSpec.Builder(NAME, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT).setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build())
        }.generateKey()
    }
    private fun box(c: Context) = c.getSharedPreferences("mac", Context.MODE_PRIVATE)
    fun keep(c: Context, m: Mac) {
        val x = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.ENCRYPT_MODE, lock()) }
        val d = x.iv + x.doFinal(JSONObject().put("at", m.at).put("key", m.key).put("name", m.name).toString().toByteArray())
        box(c).edit().putString("mac", Base64.encodeToString(d, Base64.NO_WRAP)).apply()
    }
    fun mine(c: Context): Mac? = runCatching {
        val d = Base64.decode(box(c).getString("mac", null) ?: return null, Base64.NO_WRAP)
        val x = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.DECRYPT_MODE, lock(), GCMParameterSpec(128, d, 0, 12)) }
        val j = JSONObject(String(x.doFinal(d, 12, d.size - 12))); Mac(j.getString("at"), j.getString("key"), j.getString("name"))
    }.getOrNull()
    fun forget(c: Context) = box(c).edit().clear().apply()
}
