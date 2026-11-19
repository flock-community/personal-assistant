package community.flock.personalassistant

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ClientPageTest {
    private val address = "https://laptop.tail1234.ts.net"

    private fun loading(): ClientPage = ClientPage().apply {
        loading(address)
        started()
    }

    @Test
    fun `a page is connecting until the client says hello`() {
        val page = loading()
        assertTrue(page.connecting)
        assertFalse("nothing to ask the page", page.finished())
        assertTrue("a page that loaded is no client yet", page.connecting)
        page.heard()
        assertTrue(page.arrived)
        assertFalse(page.connecting)
        assertFalse(page.failed)
    }

    @Test
    fun `a page that loaded but never said hello is no client`() {
        // A wrong address that answers: another site, or a page of tailscale serve.
        val page = loading()
        assertFalse(page.finished())
        page.timedOut()
        assertTrue(page.failed)
        assertFalse(page.connecting)
    }

    @Test
    fun `an address that does not answer in time is unreachable`() {
        val page = loading()
        page.timedOut()
        assertTrue(page.failed)
    }

    @Test
    fun `a late hello still brings the client`() {
        val page = loading()
        page.timedOut()
        page.heard()
        assertFalse(page.failed)
        assertTrue(page.arrived)
    }

    @Test
    fun `a time out after the client came changes nothing`() {
        val page = loading()
        page.heard()
        page.timedOut()
        assertFalse(page.failed)
    }

    @Test
    fun `a failed fetch that the service worker answered with the shell waits for its hello`() {
        val page = loading()
        page.fetchFailed()
        assertTrue("ask the page for its shell", page.finished())
        page.shell(present = true)
        assertFalse(page.failed)
        assertTrue(page.connecting)
        page.heard()
        assertTrue(page.arrived)
    }

    @Test
    fun `a failed fetch without a shell is no client`() {
        val page = loading()
        page.fetchFailed()
        assertTrue(page.finished())
        assertFalse("not failed before the page was asked", page.failed)
        page.shell(present = false)
        assertTrue(page.failed)
    }

    @Test
    fun `the page stays failed while it is tried again, until the client says hello`() {
        val page = loading()
        page.fetchFailed()
        page.finished()
        page.shell(present = false)

        // The laptop is still out of reach.
        page.loading(address)
        page.started()
        assertTrue("Unreachable shows while the next try runs", page.failed)
        page.fetchFailed()
        assertTrue(page.finished())
        page.shell(present = false)
        assertTrue(page.failed)

        // The laptop is back.
        page.started()
        assertFalse(page.finished())
        assertTrue("a page alone is no proof", page.failed)
        page.heard()
        assertFalse(page.failed)
    }

    @Test
    fun `a reload of the client keeps it on screen`() {
        val page = loading()
        page.heard()
        page.loading(address)
        page.started()
        assertFalse(page.connecting)
        assertFalse(page.finished())
        assertFalse(page.failed)
    }

    @Test
    fun `a new address connects again`() {
        val page = loading()
        page.heard()
        page.loading("https://other.tail1234.ts.net")
        assertTrue(page.connecting)
        page.timedOut()
        assertTrue(page.failed)
    }

    @Test
    fun `a failure of the page before does not count against the next`() {
        val page = loading()
        page.fetchFailed()
        page.started()
        assertFalse(page.finished())
        assertFalse(page.failed)
    }
}
