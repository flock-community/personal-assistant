package community.flock.personalassistant

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ClientPageTest {
    @Test
    fun `a page that loads is the client`() {
        val page = ClientPage()
        page.started()
        assertFalse("nothing to ask the page", page.finished())
        assertFalse(page.failed)
    }

    @Test
    fun `a failed fetch that the service worker answered with the shell is the client`() {
        val page = ClientPage()
        page.started()
        page.fetchFailed()
        assertTrue("ask the page for its shell", page.finished())
        page.shell(present = true)
        assertFalse(page.failed)
    }

    @Test
    fun `a failed fetch without a shell is no client`() {
        val page = ClientPage()
        page.started()
        page.fetchFailed()
        assertTrue(page.finished())
        assertFalse("not failed before the page was asked", page.failed)
        page.shell(present = false)
        assertTrue(page.failed)
    }

    @Test
    fun `the page stays failed while it is tried again, until the client loads`() {
        val page = ClientPage()
        page.started()
        page.fetchFailed()
        page.finished()
        page.shell(present = false)

        // The laptop is still out of reach.
        page.started()
        assertTrue("Unreachable shows while the next try runs", page.failed)
        page.fetchFailed()
        assertTrue(page.finished())
        page.shell(present = false)
        assertTrue(page.failed)

        // The laptop is back.
        page.started()
        assertFalse(page.finished())
        assertFalse(page.failed)
    }

    @Test
    fun `a failure of the page before does not count against the next`() {
        val page = ClientPage()
        page.started()
        page.fetchFailed()
        page.started()
        assertFalse(page.finished())
        assertFalse(page.failed)
    }
}
