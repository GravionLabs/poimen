package dev.gravionlabs.poimen.mobile

import android.security.keystore.KeyPermanentlyInvalidatedException
import javax.crypto.AEADBadTagException

/**
 * Which failures of the Android Keystore mean the device key is lost for good. Every other one
 * may pass and must reach the core as an error, or one hiccup replaces the key and every pairing
 * is lost.
 *
 * `UnrecoverableKeyException` is not among them: since Android 12, `KeyStore.getKey` wraps every
 * keystore2 error but `KEY_NOT_FOUND` (which it answers with `null`) in it, a busy or restarting
 * daemon included.
 */
internal object KeyLoss {
    /** The key can no longer decrypt the file: the file is lost, a new key may replace it. */
    fun lostForGood(e: Throwable): Boolean = invalidated(e) || e is AEADBadTagException

    /** The Keystore key itself is invalidated for good. */
    fun invalidated(e: Throwable): Boolean = e is KeyPermanentlyInvalidatedException
}
