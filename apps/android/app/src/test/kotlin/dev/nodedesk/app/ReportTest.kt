package dev.nodedesk.app

import org.junit.Assert.assertEquals
import org.junit.Test

class ReportTest {
    @Test
    fun aReportSaysWhatItIsAbout() = assertEquals(
        "NodeDesk 2.15.0, Maker Phone, Android 16\n\n12-31 20:00:01.000 I/NodeDesk( 1): Online\n",
        report("2.15.0", "Maker Phone", "16", listOf("--------- beginning of main", "12-31 20:00:01.000 I/NodeDesk( 1): Online")),
    )
}
