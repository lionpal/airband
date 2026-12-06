package dev.airband.app

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.io.File
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import uniffi.airband_radio.SecretPlace
import uniffi.airband_radio.SecretRead
import uniffi.airband_radio.Vault

/// Where the core keeps secrets on this phone: each under its name, sealed with a key the Android Keystore holds
/// and never lets out of this device (in its secure hardware where the phone has it). What the iPhone keeps in
/// its Keychain. A file that is there but cannot be opened (the key gone with a restored backup) reads as failed,
/// for the core to decide what comes of it, never as nothing.
class KeystoreVault(context: Context) : Vault {
    private val folder = File(context.noBackupFilesDir, "vault").apply { mkdirs() }
    private val lock = Any()

    private fun key(): SecretKey {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (store.getKey(ALIAS, null) as? SecretKey)?.let { return it }
        val made = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        made.init(
            KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build(),
        )
        return made.generateKey()
    }

    /// The two places the core names are two folders: what the app shares with what wakes it, and the app's own.
    private fun file(place: SecretPlace, name: String): File {
        val safe = name.map { if (it.isLetterOrDigit() || it == '.' || it == '-' || it == '_') it else '_' }.joinToString("")
        return File(File(folder, place.name.lowercase()).apply { mkdirs() }, safe)
    }

    override fun read(place: SecretPlace, name: String): SecretRead = synchronized(lock) {
        val f = file(place, name)
        if (!f.exists()) return SecretRead.Nothing
        try {
            val sealed = f.readBytes()
            val cipher = Cipher.getInstance(TRANSFORM)
            cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, sealed, 0, IV))
            SecretRead.Found(cipher.doFinal(sealed, IV, sealed.size - IV))
        } catch (e: Exception) {
            Log.line("the vault could not open $name: ${e.javaClass.simpleName}")
            SecretRead.Failed(-1)
        }
    }

    override fun write(place: SecretPlace, name: String, bytes: ByteArray): Boolean = synchronized(lock) {
        try {
            val cipher = Cipher.getInstance(TRANSFORM)
            cipher.init(Cipher.ENCRYPT_MODE, key())
            val iv = cipher.iv
            val f = file(place, name)
            val tmp = File(f.parentFile, f.name + ".new")
            tmp.writeBytes(iv + cipher.doFinal(bytes))
            tmp.renameTo(f)
        } catch (e: Exception) {
            Log.line("the vault could not keep $name: ${e.javaClass.simpleName}")
            false
        }
    }

    override fun delete(place: SecretPlace, name: String): Boolean = synchronized(lock) {
        val f = file(place, name)
        !f.exists() || f.delete()
    }

    private companion object {
        const val ALIAS = "airband.vault"
        const val TRANSFORM = "AES/GCM/NoPadding"
        const val IV = 12
    }
}
