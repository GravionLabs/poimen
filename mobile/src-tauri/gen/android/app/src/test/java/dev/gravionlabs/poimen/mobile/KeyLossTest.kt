package dev.gravionlabs.poimen.mobile

import java.io.IOException
import java.security.InvalidKeyException
import java.security.KeyStoreException
import java.security.ProviderException
import java.security.UnrecoverableKeyException
import javax.crypto.AEADBadTagException
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

// `KeyPermanentlyInvalidatedException` is a stub of android.jar on the JVM and cannot be made.
class KeyLossTest {
    @Test
    fun anAlteredFileIsLostForGood() {
        assertTrue(KeyLoss.lostForGood(AEADBadTagException()))
    }

    @Test
    fun aKeystoreErrorWrappedByGetKeyIsTemporary() {
        // keystore2 answering BACKEND_BUSY or SYSTEM_ERROR, as `KeyStore.getKey` reports it.
        val busy = UnrecoverableKeyException("Failed to obtain information about key")
        assertFalse(KeyLoss.lostForGood(busy))
        assertFalse(KeyLoss.invalidated(busy))
    }

    @Test
    fun otherKeystoreErrorsAreTemporary() {
        val errors = listOf(
            KeyStoreException(),
            ProviderException(),
            InvalidKeyException(),
            IOException(),
            IllegalStateException(),
        )
        for (e in errors) {
            assertFalse(e.toString(), KeyLoss.lostForGood(e))
            assertFalse(e.toString(), KeyLoss.invalidated(e))
        }
    }

    @Test
    fun anAlteredFileLeavesTheKeystoreKey() {
        assertFalse(KeyLoss.invalidated(AEADBadTagException()))
    }
}
