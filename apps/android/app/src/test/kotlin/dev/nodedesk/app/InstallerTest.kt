package dev.nodedesk.app

import android.content.pm.PackageInstaller
import org.junit.Assert.assertEquals
import org.junit.Test

class InstallerTest {
    @Test
    fun everyAnswerOfAndroidMeansSomething() {
        val means = mapOf(
            PackageInstaller.STATUS_PENDING_USER_ACTION to Reply.Asks,
            PackageInstaller.STATUS_SUCCESS to null,
            PackageInstaller.STATUS_FAILURE_ABORTED to Reply.No,
            PackageInstaller.STATUS_FAILURE_BLOCKED to Reply.Failed(Fault.Blocked),
            PackageInstaller.STATUS_FAILURE_CONFLICT to Reply.Failed(Fault.OtherCopy),
            PackageInstaller.STATUS_FAILURE_INCOMPATIBLE to Reply.Failed(Fault.Unfit),
            PackageInstaller.STATUS_FAILURE_STORAGE to Reply.Failed(Fault.NoRoom),
            PackageInstaller.STATUS_FAILURE_INVALID to Reply.Failed(Fault.Android),
            PackageInstaller.STATUS_FAILURE to Reply.Failed(Fault.Android),
            // STATUS_FAILURE_TIMEOUT, and one of a later Android.
            8 to Reply.Failed(Fault.Android), 99 to Reply.Failed(Fault.Android),
        )
        assertEquals(means, means.mapValues { (status, _) -> reply(status, null) })
    }

    @Test
    fun anAppWhoseMakerIsNotKnownWasNotRefusedByThePerson() {
        assertEquals(Reply.Failed(Fault.NoInternet), reply(PackageInstaller.STATUS_FAILURE_ABORTED, 1))
        for (why in listOf(0, 2, 7)) assertEquals(Reply.Failed(Fault.Blocked), reply(PackageInstaller.STATUS_FAILURE_ABORTED, why))
    }
}
