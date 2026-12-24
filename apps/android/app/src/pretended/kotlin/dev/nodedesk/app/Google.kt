package dev.nodedesk.app

import android.content.Context
import androidx.activity.result.ActivityResult
import java.io.File

/**
 * Signs in to the pretended Google of crates/account, which takes everybody at
 * their word. Only versions that are built with -Pgoogle have it, see README.md.
 */
class Google(private val context: Context) : SignIn {
    override fun ask(answer: (Answer) -> Unit) = answer(Answer.Allowed)
    override fun read(result: ActivityResult) = Answer.Allowed

    override fun token(email: String?, refused: String?): String {
        val person = File(context.filesDir, "person")
        val token = "person:" + (email ?: if (person.exists()) person.readText() else "ann@example.com")
        return if (token == refused) "" else token
    }
}
