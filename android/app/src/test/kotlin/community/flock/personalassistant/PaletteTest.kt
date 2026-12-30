package community.flock.personalassistant

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class PaletteTest {
    @Test
    fun `css writes alpha last, android first`() {
        assertEquals(0x474FD8FF, Palette.argb("#4fd8ff47"))
        assertEquals(0xFF03070D.toInt(), Palette.argb(" #03070DFF "))
        assertEquals("#4fd8ff47", Palette.css(0x474FD8FF))
        assertEquals("#03070dff", Palette.css(0xFF03070D.toInt()))
        assertEquals("#00000000", Palette.css(0))
    }

    @Test
    fun `only #rrggbbaa is a colour`() {
        for (not in listOf("", "#4fd8ff", "4fd8ff47", "#4fd8ff4g", "#4fd8ff477", "red")) assertNull(not, Palette.argb(not))
    }

    @Test
    fun `a role the client did not send, or sent unreadably, keeps the default theme's colour`() {
        val palette = Palette.of(mapOf("page" to "#f4f5f7ff", "ink" to "dark", "no-such-role" to "#000000ff"))
        assertEquals(0xFFF4F5F7.toInt(), palette[Role.Page])
        assertEquals(Palette.Default[Role.Ink], palette[Role.Ink])
        assertEquals(0xFFD6F1FF.toInt(), palette[Role.Ink])
    }

    @Test
    fun `the palette comes back from the settings as it went in`() {
        val palette = Palette.of(mapOf("page" to "#f4f5f7ff", "line" to "#8a93a35c", "vignette" to "#6b748426"))
        assertEquals(palette, Palette.stored(palette.stored()))
        assertEquals(0x5C8A93A3, Palette.stored(palette.stored())[Role.Line])
    }

    @Test
    fun `nothing stored, or something else, is the default`() {
        assertEquals(Palette.Default, Palette.stored(null))
        assertEquals(Palette.Default, Palette.stored("gilded"))
    }

    @Test
    fun `a light page is a light look`() {
        assertFalse(Palette.Default.light)
        assertTrue(Palette.of(mapOf("page" to "#f4f5f7ff")).light)
        assertFalse(Palette.of(mapOf("page" to "#1c1c20ff")).light)
    }
}
