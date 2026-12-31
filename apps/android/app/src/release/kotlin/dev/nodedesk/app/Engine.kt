package dev.nodedesk.app

import android.content.Context

@Suppress("UNUSED_PARAMETER") // The debug build needs it.
fun engine(context: Context): Engine? = Core.takeIf { it.ready }

@Suppress("UNUSED_PARAMETER") // Here too.
fun installs(real: Installs, reply: (Reply) -> Unit) = real

fun ears(context: Context): Ears = PhoneEars(context)

@Suppress("UNUSED_PARAMETER") // And here.
fun sound(context: Context): () -> Sound? = PhoneSound::open
