package dev.nodedesk.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What the list of the PCs shows. */
class ListTest {
    private fun pc(id: String, here: Here? = null, seen: Long? = null) = Device(id, "PC $id", true, null, here, null, seen)
    private fun account(problem: Problem?, vararg pcs: Device) = Event.Account(AccountState.In, null, problem, "Phone", pcs.toList())

    @Test
    fun theStatusNeverSaysMoreThanIsKnown() {
        fun online(here: Here?, seen: Long? = null) = status(pc("a", here, seen), network = true, internet = true)
        assertEquals(Status(Mark.Online, R.string.here_yes), online(Here.Yes, 90))
        assertEquals(Status(Mark.Off, R.string.here_off), online(Here.Off, 90))
        assertEquals(Status(Mark.Offline, R.string.here_no), online(Here.No))
        assertEquals(Status(Mark.Offline, R.string.here_no_seen, 90), online(Here.No, 90))
        assertEquals("it may be off by now", Status(Mark.Old, R.string.here_seen, 90), online(null, 90))
        assertEquals(Status(Mark.Unknown, R.string.here_unknown), online(null))
        for (last in Here.entries) assertEquals(
            "$last was some time ago", Status(Mark.Old, R.string.here_seen, 90),
            status(pc("a", null, 90).copy(last = Last(last, 95)), network = true, internet = true),
        )
    }

    @Test
    fun withoutANetworkOnlyThePastIsKnown() {
        for (here in listOf(null) + Here.entries) {
            assertEquals("$here", Status(Mark.Old, R.string.here_seen, 90), status(pc("a", here, 90), network = false, internet = false))
            assertNull("$here", status(pc("a", here), network = false, internet = false))
        }
    }

    @Test
    fun aProblemWithGoogleDoesNotHideAnAnswer() {
        val (yes, off, no, silent) = listOf(pc("a", Here.Yes), pc("b", Here.Off), pc("c", Here.No), pc("d", null, 90))
        assertTrue(internet(true, account(null, silent)))
        assertTrue("another problem says nothing about the network", internet(true, account(Problem.Failed)))
        assertFalse(internet(true, account(Problem.NoInternet, no, silent)))
        assertTrue("it has answered over the internet", internet(true, account(Problem.NoInternet, silent, yes)))
        assertTrue(internet(true, account(Problem.NoInternet, off)))
        assertFalse("Android knows better", internet(false, account(null, yes)))
        // The page shows what is known in any case.
        assertEquals(Mark.Online, status(yes, network = true, internet = false)?.mark)
        assertNull(status(pc("e"), network = true, internet = false))
        assertNull("no PC could answer, so nothing is known about this one", status(no, network = true, internet = false))
        assertEquals(Status(Mark.Old, R.string.here_seen, 90), status(pc("f", Here.No, 90), network = true, internet = false))
    }

    @Test
    fun thePcUsedLastIsTheFirstOneAndStaysIt() {
        val (a, b, c) = listOf(pc("a"), pc("b"), pc("c"))
        assertEquals(emptyList<Device>(), ordered(emptyList(), null))
        assertEquals("the list begins with it", listOf(a, b, c), ordered(listOf(a, b, c), null))
        assertEquals("nothing jumps while somebody looks", listOf(a, b, c), ordered(listOf(b, a, c), "a"))
        val renamed = a.copy(name = "Home")
        assertEquals(listOf(renamed, b), ordered(listOf(b, renamed), "a"))
        assertEquals("it was removed", listOf(b, c), ordered(listOf(b, c), "a"))
    }

    @Test
    fun aPcIsFoundByAPartOfItsName() {
        val pcs = listOf("Office", "Laptop", "Home office").map { pc(it).copy(name = it) }
        assertEquals(listOf("Office", "Home office"), find(pcs, " oFFice ").map { it.name })
        assertEquals(emptyList<Device>(), find(pcs, "kitchen"))
        assertEquals(pcs, find(pcs, " "))
    }
}
