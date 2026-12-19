package dev.gravionlabs.poimen.mobile

import android.app.Activity
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.KeyProperties
import android.util.AtomicFile
import android.util.Log
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import java.io.FileNotFoundException
import java.io.IOException
import java.security.KeyStore
import java.security.UnrecoverableKeyException
import java.util.concurrent.Executors
import javax.crypto.AEADBadTagException
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * The device key of poimen (ADR 0037), called by the Rust core only (`keystore/android.rs`): the
 * Rust side of the plugin refuses every command of the webview.
 *
 * One file in `noBackupFilesDir`: private to the app, left out of backups and device transfers,
 * removed with the app. It holds a version byte, the nonce and the AES-GCM ciphertext with its
 * tag, under a non-exportable AES-256 key of the Android Keystore.
 *
 * Never log or answer with an exception or its message: it may quote the arguments, which hold
 * the key.
 */
@TauriPlugin
class DeviceKeyPlugin(private val activity: Activity) : Plugin(activity) {
    // One thread: the calls run in the order they arrive.
    private val executor = Executors.newSingleThreadExecutor()

    private class Unreadable : Exception()

    @Command
    fun load(invoke: Invoke) = run(invoke, "read") { _ ->
        val answer = JSObject()
        try {
            val key = read()
            if (key == null) {
                answer.put("status", "notFound")
            } else {
                answer.put("status", "found")
                answer.put("key", key)
            }
        } catch (e: Unreadable) {
            Log.w(TAG, "the device key is lost, the machines must pair again")
            answer.put("status", "unreadable")
        }
        answer
    }

    @Command
    fun store(invoke: Invoke) = run(invoke, "store") { args ->
        write(args.getString("key") ?: throw IllegalArgumentException())
        null
    }

    private fun run(invoke: Invoke, action: String, block: (JSObject) -> JSObject?) {
        executor.execute {
            val answer = try {
                block(invoke.getArgs())
            } catch (e: Throwable) {
                // The class name says what failed and holds no argument.
                Log.w(TAG, "could not $action the device key: ${e.javaClass.simpleName}")
                invoke.reject("could not $action the device key")
                return@execute
            }
            if (answer == null) invoke.resolve() else invoke.resolve(answer)
        }
    }

    private fun file() = File(activity.noBackupFilesDir, FILE)

    private fun existingKey(): SecretKey? {
        val store = KeyStore.getInstance(KEYSTORE).apply { load(null) }
        return store.getKey(ALIAS, null) as SecretKey?
    }

    private fun newKey(): SecretKey {
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE)
        generator.init(
            KeyGenParameterSpec.Builder(
                ALIAS,
                KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
            )
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build()
        )
        return generator.generateKey()
    }

    /**
     * The key, `null` without a file. Throws [Unreadable] only when the key is lost for good: the
     * Keystore key is gone or invalidated, or the file is not ours or was altered. Any other
     * failure (a busy keystore daemon, a file that cannot be opened) passes on, so the call is
     * rejected and the core keeps the key instead of replacing it.
     */
    private fun read(): String? {
        val bytes = try {
            AtomicFile(file()).readFully()
        } catch (e: FileNotFoundException) {
            // Also thrown for a file that is there and cannot be opened.
            if (file().exists()) throw e
            return null
        }
        if (bytes.size < 1 + NONCE_BYTES + TAG_BYTES || bytes[0] != VERSION) throw Unreadable()
        try {
            val key = existingKey() ?: throw Unreadable()
            val cipher = Cipher.getInstance(TRANSFORMATION)
            val nonce = GCMParameterSpec(TAG_BYTES * 8, bytes, 1, NONCE_BYTES)
            cipher.init(Cipher.DECRYPT_MODE, key, nonce)
            cipher.updateAAD(AAD)
            val start = 1 + NONCE_BYTES
            return String(cipher.doFinal(bytes, start, bytes.size - start))
        } catch (e: Exception) {
            throw if (e is Unreadable || lostForGood(e)) Unreadable() else e
        }
    }

    /** The failures that mean the key is lost for good; every other one may pass. */
    private fun lostForGood(e: Exception) =
        e is UnrecoverableKeyException ||
            e is KeyPermanentlyInvalidatedException ||
            e is AEADBadTagException

    private fun encrypt(key: SecretKey, text: String): ByteArray {
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, key)
        cipher.updateAAD(AAD)
        val ciphertext = cipher.doFinal(text.toByteArray())
        check(cipher.iv.size == NONCE_BYTES)
        return byteArrayOf(VERSION) + cipher.iv + ciphertext
    }

    private fun write(text: String) {
        val bytes = try {
            encrypt(existingKey() ?: newKey(), text)
        } catch (e: Exception) {
            // Only a key that is lost for good is replaced: the file under it is lost already.
            if (e !is KeyPermanentlyInvalidatedException && e !is UnrecoverableKeyException) throw e
            KeyStore.getInstance(KEYSTORE).apply { load(null) }.deleteEntry(ALIAS)
            encrypt(newKey(), text)
        }
        val file = AtomicFile(file())
        val out = file.startWrite()
        try {
            out.write(bytes)
        } catch (e: Throwable) {
            file.failWrite(out)
            throw e
        }
        file.finishWrite(out)
        // `finishWrite` only logs a failed sync or rename.
        if (!file.readFully().contentEquals(bytes)) throw IOException()
    }

    private companion object {
        const val TAG = "PoimenDeviceKey"
        const val KEYSTORE = "AndroidKeyStore"
        const val ALIAS = "poimen-device-key"
        const val FILE = "device-key"
        const val TRANSFORMATION = "AES/GCM/NoPadding"
        const val NONCE_BYTES = 12
        const val TAG_BYTES = 16
        const val VERSION: Byte = 1
        val AAD = "poimen-device-key".toByteArray()
    }
}
