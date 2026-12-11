package app.lastro.wallet

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.KeyProperties
import androidx.biometric.BiometricPrompt
import androidx.core.content.ContextCompat
import androidx.fragment.app.FragmentActivity
import kotlinx.coroutines.suspendCancellableCoroutine
import uniffi.lastro_core.RawKey
import java.io.File
import java.security.KeyFactory
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.PrivateKey
import java.security.spec.MGF1ParameterSpec
import java.security.spec.X509EncodedKeySpec
import javax.crypto.Cipher
import javax.crypto.spec.OAEPParameterSpec
import javax.crypto.spec.PSource
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException

class VaultException(message: String) : Exception(message)

/**
 * Cofre de chaves no Android.
 *
 * O Keystore do aparelho não tem a curva das chaves Antelope (secp256k1), então cada chave privada
 * fica guardada cifrada por uma chave RSA que mora no hardware do celular:
 * - cifrar (guardar) usa só a metade pública: importar 70 chaves não pede digital nenhuma;
 * - decifrar (assinar) exige a digital, e a liberação é feita pelo hardware para aquela operação
 *   específica (BiometricPrompt com CryptoObject), não por uma checagem na interface;
 * - saber se uma chave existe é só ver se o arquivo existe: nada é decifrado.
 *
 * Se as digitais do aparelho mudarem, o Android invalida a chave RSA e as chaves guardadas ficam
 * ilegíveis para sempre. A recuperação é importar de novo o backup.
 */
object Vault {
    private const val ALIAS = "lastro.wrap.v1"
    private const val TRANSFORMATION = "RSA/ECB/OAEPPadding"
    private val oaep = OAEPParameterSpec("SHA-256", "MGF1", MGF1ParameterSpec.SHA1, PSource.PSpecified.DEFAULT)

    private fun keystore(): KeyStore = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }

    private fun dir(context: Context) = File(context.filesDir, "keys").apply { mkdirs() }

    private fun file(context: Context, publicKey: String): File {
        if (!publicKey.all { it.isLetterOrDigit() }) throw VaultException(context.getString(R.string.error_invalid_public_key))
        return File(dir(context), "$publicKey.key")
    }

    fun has(context: Context, publicKey: String?): Boolean =
        publicKey != null && runCatching { file(context, publicKey).exists() }.getOrDefault(false)

    fun count(context: Context): Int = dir(context).listFiles()?.size ?: 0

    private fun ensureWrappingKey(context: Context) {
        if (keystore().containsAlias(ALIAS)) return
        val spec = KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_DECRYPT)
            .setKeySize(2048)
            .setDigests(KeyProperties.DIGEST_SHA256, KeyProperties.DIGEST_SHA1)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_RSA_OAEP)
            .setUserAuthenticationRequired(true)
            .setUserAuthenticationParameters(0, KeyProperties.AUTH_BIOMETRIC_STRONG)
            .setInvalidatedByBiometricEnrollment(true)
            .build()
        try {
            KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_RSA, "AndroidKeyStore").run {
                initialize(spec)
                generateKeyPair()
            }
        } catch (e: Exception) {
            throw VaultException(context.getString(R.string.error_enroll_fingerprint))
        }
    }

    /** Guarda uma chave privada cifrada. Não pede digital. Zera os bytes recebidos. */
    fun store(context: Context, key: RawKey) {
        try {
            ensureWrappingKey(context)
            val stored = keystore().getCertificate(ALIAS).publicKey
            // A metade pública é recriada fora do Keystore para poder cifrar sem autenticação.
            val public = KeyFactory.getInstance("RSA").generatePublic(X509EncodedKeySpec(stored.encoded))
            val cipher = Cipher.getInstance(TRANSFORMATION).apply { init(Cipher.ENCRYPT_MODE, public, oaep) }
            file(context, key.publicKey).writeBytes(cipher.doFinal(key.privateKey))
        } finally {
            key.privateKey.fill(0)
        }
    }

    fun delete(context: Context, publicKey: String) {
        file(context, publicKey).delete()
    }

    /** Apaga tudo: usado quando o Android invalidou a chave do hardware. */
    fun reset(context: Context) {
        dir(context).listFiles()?.forEach { it.delete() }
        runCatching { keystore().deleteEntry(ALIAS) }
    }

    /**
     * Pede a digital e devolve a chave privada decifrada (32 bytes).
     * Quem chama usa e zera o resultado em seguida.
     */
    suspend fun unwrap(activity: FragmentActivity, publicKey: String, reason: String): ByteArray {
        val blob = file(activity, publicKey).takeIf { it.exists() }?.readBytes()
            ?: throw VaultException(activity.getString(R.string.error_no_key_for_account))
        val cipher = try {
            val private = keystore().getKey(ALIAS, null) as? PrivateKey
                ?: throw VaultException(activity.getString(R.string.error_device_key_gone))
            Cipher.getInstance(TRANSFORMATION).apply { init(Cipher.DECRYPT_MODE, private, oaep) }
        } catch (e: KeyPermanentlyInvalidatedException) {
            reset(activity)
            throw VaultException(activity.getString(R.string.error_fingerprints_changed))
        }
        val unlocked = suspendCancellableCoroutine { continuation ->
            val prompt = BiometricPrompt(activity, ContextCompat.getMainExecutor(activity),
                object : BiometricPrompt.AuthenticationCallback() {
                    override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
                        val c = result.cryptoObject?.cipher
                        if (c == null) continuation.resumeWithException(VaultException(activity.getString(R.string.error_auth_no_key)))
                        else continuation.resume(c)
                    }

                    override fun onAuthenticationError(errorCode: Int, errString: CharSequence) {
                        continuation.resumeWithException(VaultException(activity.getString(R.string.error_auth_cancelled)))
                    }
                })
            val info = BiometricPrompt.PromptInfo.Builder()
                .setTitle("Lastro")
                .setSubtitle(reason)
                .setNegativeButtonText(activity.getString(R.string.cancel))
                .setAllowedAuthenticators(androidx.biometric.BiometricManager.Authenticators.BIOMETRIC_STRONG)
                .build()
            prompt.authenticate(info, BiometricPrompt.CryptoObject(cipher))
            continuation.invokeOnCancellation { prompt.cancelAuthentication() }
        }
        return try {
            unlocked.doFinal(blob)
        } catch (e: Exception) {
            throw VaultException(activity.getString(R.string.error_open_key))
        }
    }
}
