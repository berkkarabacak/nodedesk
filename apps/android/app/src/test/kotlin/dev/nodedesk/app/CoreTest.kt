package dev.nodedesk.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.lang.invoke.MethodType
import java.lang.reflect.Modifier

// The app and its library find each other by names. A wrong one is only noticed when somebody uses it, and then the app is gone.

class CoreTest {
    private fun rust(file: String) = File("../core/src/android/$file").readText()

    private val types = mapOf(
        Void.TYPE to "", String::class.java to "JString", Boolean::class.java to "u8", Int::class.java to "jint",
        Array<String>::class.java to "JObjectArray", LongArray::class.java to "JLongArray", IntArray::class.java to "JIntArray",
        ByteArray::class.java to "JByteArray",
    )

    private fun type(it: Class<*>) = types[it] ?: "JObject"

    @Test
    fun everyMethodOfTheEngineExistsInRust() {
        val here = Core::class.java.declaredMethods.filter { Modifier.isNative(it.modifiers) }
            .associate { it.name to it.parameterTypes.map(::type) + type(it.returnType) }
        val form = Regex("""#\[no_mangle]\s+extern "system" fn Java_dev_nodedesk_app_Core_(\w+)(?:<'l>)?\(([^)]*)\)(?: -> (\w+))?""")
        val there = form.findAll(rust("mod.rs")).associate { found ->
            val (name, all, returns) = found.destructured
            // The first two are the machine that runs the app and the object Core.
            name to Regex("""\w+: (\w+)""").findAll(all).map { it.groupValues[1] }.drop(2) + returns
        }
        assertEquals(here, there.mapValues { it.value.toList() })
        // Kotlin adds some of its own for functions that already do something in the interface.
        assertEquals(Engine::class.java.declaredMethods.filter { !it.isSynthetic }.map { it.name }.toSet(), here.keys)
    }

    @Test
    fun everythingThatRustCallsExistsHere() {
        for ((file, type) in mapOf("mod.rs" to Listener::class, "tokens.rs" to Tokens::class, "shelf.rs" to Shelf::class, "board.rs" to Board::class)) {
            val text = rust(file)
            for (method in type.java.declaredMethods) {
                val form = MethodType.methodType(method.returnType, method.parameterTypes).toMethodDescriptorString()
                assertTrue("${method.name} in $file", "jni_str!(\"${method.name}\")" in text)
                assertTrue("$form in $file", "jni_sig!(\"$form\")" in text)
            }
        }
    }
}
