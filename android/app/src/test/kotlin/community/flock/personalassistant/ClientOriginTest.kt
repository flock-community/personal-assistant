package community.flock.personalassistant

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assert.assertEquals
import org.junit.Test

class ClientOriginTest {
    private val address = "https://laptop.tailnet.ts.net"

    @Test
    fun `a page of the assistant is the client`() {
        assertTrue(ClientOrigin.matches(address, "https://laptop.tailnet.ts.net/"))
        assertTrue(ClientOrigin.matches(address, "https://LAPTOP.tailnet.ts.net:443/notebook?x=1#y"))
    }

    @Test
    fun `another host, scheme or port is not`() {
        assertFalse(ClientOrigin.matches(address, "https://example.com/"))
        assertFalse(ClientOrigin.matches(address, "http://laptop.tailnet.ts.net/"))
        assertFalse(ClientOrigin.matches(address, "https://laptop.tailnet.ts.net:8443/"))
        assertFalse(ClientOrigin.matches(address, "https://laptop.tailnet.ts.net.example.com/"))
    }

    @Test
    fun `an address with a port matches only that port`() {
        assertTrue(ClientOrigin.matches("http://10.0.2.2:4173", "http://10.0.2.2:4173/sessions"))
        assertFalse(ClientOrigin.matches("http://10.0.2.2:4173", "http://10.0.2.2/"))
    }

    @Test
    fun `what is not a web address is not`() {
        assertFalse(ClientOrigin.matches(address, "mailto:anouk@example.com"))
        assertFalse(ClientOrigin.matches(address, "intent://scan/#Intent;scheme=zxing;end"))
        assertFalse(ClientOrigin.matches(address, "not a url"))
        assertFalse(ClientOrigin.matches("", "https://laptop.tailnet.ts.net/"))
    }

    @Test
    fun `the bridge is offered to the address's origin, with the port only when the address names one`() {
        assertEquals("https://laptop.tailnet.ts.net", ClientOrigin.rule("https://Laptop.tailnet.ts.net/"))
        assertEquals("https://laptop.tailnet.ts.net:8443", ClientOrigin.rule("https://laptop.tailnet.ts.net:8443/path"))
        assertEquals("http://localhost:5173", ClientOrigin.rule(" http://localhost:5173 "))
        assertEquals(null, ClientOrigin.rule("laptop.tailnet.ts.net"))
        assertEquals(null, ClientOrigin.rule("file:///sdcard/page.html"))
    }
}
