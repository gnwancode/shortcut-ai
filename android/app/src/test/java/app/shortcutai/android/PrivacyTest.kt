package app.shortcutai.android

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class PrivacyTest {
    @Test
    fun redactsKeysEmailsAndCards() {
        val text = "key sk-1234567890abcdefghij email user@example.com card 4111 1111 1111 1111"
        val redacted = Privacy.redact(text)
        assertFalse(redacted.contains("sk-1234567890abcdefghij"))
        assertTrue(redacted.contains("[SECRET]"))
        assertTrue(redacted.contains("[EMAIL]"))
        assertTrue(redacted.contains("[CARD]"))
    }

    @Test
    fun leavesOrdinaryTextUntouched() {
        assertEquals("Halo, ini teks biasa.", Privacy.redact("Halo, ini teks biasa."))
    }
}
