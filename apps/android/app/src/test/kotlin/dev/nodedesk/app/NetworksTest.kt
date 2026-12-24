package dev.nodedesk.app

import org.junit.Assert.assertEquals
import org.junit.Test

class NetworksTest {
    private val told = mutableListOf<Boolean>()
    private fun took() = told.toList().also { told.clear() }

    @Test
    fun onlyRealChangesAreTold() {
        val networks = Networks<String, Int>("wifi", told::add)
        networks.use("wifi")
        networks.look(1)
        networks.look(1)
        assertEquals("the engine began with this one", emptyList<Boolean>(), took())
        networks.look(2)
        assertEquals("another address, for example", listOf(false), took())
        networks.use("mobile")
        networks.look(3)
        assertEquals(listOf(true), took())
        networks.lose()
        assertEquals("nobody can be reached now", emptyList<Boolean>(), took())
        networks.use("mobile")
        networks.look(4)
        assertEquals(listOf(true), took())
    }

    @Test
    fun aPhoneThatBeganWithoutANetworkTellsTheFirstOne() {
        Networks<String, Int>(null, told::add).use("wifi")
        assertEquals(listOf(true), took())
    }
}
