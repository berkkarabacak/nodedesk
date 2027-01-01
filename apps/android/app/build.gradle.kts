import groovy.json.JsonSlurper
import org.gradle.api.artifacts.component.ModuleComponentIdentifier
import org.gradle.process.ExecOperations
import java.util.zip.ZipFile
import javax.inject.Inject

plugins {
    alias(libs.plugins.android)
    alias(libs.plugins.compose)
}

/** The address of the pretended Google, only for test versions. See README.md. */
val google = providers.gradleProperty("google").orNull

/** Another list of new versions and the key that signs it, also only for test versions. */
val news = providers.gradleProperty("news").orNull
val newsKey = providers.gradleProperty("newsKey").orNull

/** The number of a version that does not exist, such as 9.9.9, for trying an update. */
val newer = providers.gradleProperty("newer").orNull

fun text(value: String?) = value?.let { "\"$it\"" } ?: "null"

android {
    namespace = "dev.nodedesk.app"
    compileSdk = 36
    ndkVersion = "27.1.12297006"

    defaultConfig {
        applicationId = "dev.nodedesk.app"
        minSdk = 28
        targetSdk = 36
        versionCode = 22400
        versionName = "2.24.0"
        newer?.let { versionName = it; versionCode = it.split('.').fold(0) { all, part -> all * 100 + part.toInt() } }
        // Those the engine is built for. An older phone must not get an app without it.
        ndk.abiFilters += Engine.TARGETS.keys
        buildConfigField("String", "GOOGLE", text(google))
        buildConfigField("String", "NEWS", text(news))
        buildConfigField("String", "NEWS_KEY", text(newsKey))
    }
    // Only one of the two is ever inside the app.
    sourceSets["main"].kotlin.directories += if (google == null) "src/google/kotlin" else "src/pretended/kotlin"
    // Libraries only come from the task below, never from an older build by hand.
    sourceSets["main"].jniLibs.directories.clear()
    // The key of the published versions, see README.md.
    val key = providers.environmentVariable("NODEDESK_KEY").orNull
    check(key == null || listOfNotNull(google, news, newsKey, newer).isEmpty()) { "A published version must not know a pretended Google, another list of new versions or a number of its own." }
    signingConfigs.create("published") {
        storeFile = key?.let(::file)
        storePassword = providers.environmentVariable("NODEDESK_KEY_PASSWORD").orNull
        keyAlias = "nodedesk"
        keyPassword = storePassword
    }
    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "keep.pro")
            signingConfig = signingConfigs.getByName(if (key == null) "debug" else "published")
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures.compose = true
    buildFeatures.buildConfig = true
    // The app speaks English, so the libraries should not speak anything else.
    androidResources.localeFilters += "en"
    dependenciesInfo.includeInApk = false
    dependenciesInfo.includeInBundle = false
    testOptions.unitTests.isReturnDefaultValues = true
}

/** The texts of the about page: the licence of NodeDesk and those of everything inside. */
abstract class Papers @Inject constructor(private val run: ExecOperations) : DefaultTask() {
    @get:InputFile abstract val licence: RegularFileProperty
    @get:InputFile abstract val script: RegularFileProperty
    @get:InputFile abstract val crates: RegularFileProperty
    @get:InputFile abstract val icons: RegularFileProperty
    @get:Input abstract val libraries: ListProperty<String>

    /** The files of the libraries that come from Google and not from the makers of Android or Kotlin. */
    @get:InputFiles abstract val fromGoogle: ConfigurableFileCollection
    @get:OutputDirectory abstract val folder: DirectoryProperty

    @TaskAction
    fun write() {
        val raw = folder.dir("raw").get().asFile.apply { mkdirs() }
        licence.get().asFile.copyTo(raw.resolve("licence.txt"), overwrite = true)
        val (google, others) = libraries.get().partition { it.startsWith("$SERVICES:") }
        val list = temporaryDir.resolve("libraries.txt").apply { writeText(others.joinToString("\n")) }
        val included = raw.resolve("included.txt")
        run.exec { commandLine("node", script.get().asFile, "android", included, list) }
        for (text in listOf(icons.get().asFile.readText(), terms(google)) + inside()) included.appendText("\n$LINE\n$text")
    }

    /** The script does not know their terms, which are not those of free software. */
    private fun terms(names: List<String>) = names.joinToString(
        "\n", "For signing in with Google the app also contains the libraries below. Google offers them under the\n" +
            "Android Software Development Kit License Agreement, https://developer.android.com/studio/terms.html\n" +
            "The licence of NodeDesk allows this with an additional permission under section 7 of the GPL. Its text is in\n" +
            "https://github.com/berkkarabacak/nodedesk/blob/main/LICENSE-EXCEPTION.md\n\n", "\n",
    ) { it.substringBeforeLast(':') + " " + it.substringAfterLast(':') }

    /** What is in those libraries from others, every text once. */
    @Suppress("UNCHECKED_CAST")
    private fun inside(): List<String> {
        val texts = linkedMapOf<String, Pair<String, MutableSet<String>>>()
        for (file in fromGoogle) ZipFile(file).use { zip ->
            fun read(name: String) = zip.getEntry(name)?.let { zip.getInputStream(it).readBytes() } ?: ByteArray(0)
            val all = read("third_party_licenses.txt")
            val places = if (all.isEmpty()) emptyMap() else JsonSlurper().parse(read("third_party_licenses.json")) as Map<String, Map<String, Int>>
            for ((name, place) in places) {
                val text = String(all, place.getValue("start"), place.getValue("length")).trim()
                texts.getOrPut(text.replace(Regex("\\s+"), " ")) { text to sortedSetOf() }.second += name
            }
        }
        return texts.values.map { (text, names) -> "For ${names.joinToString()}:\n\n$text\n" }
    }

    companion object {
        const val SERVICES = "com.google.android.gms"
        private val LINE = "-".repeat(72)
    }
}

/** The Rust half of the app, built from core and the crates it uses. */
@UntrackedTask(because = "Cargo knows what has changed.")
abstract class Engine @Inject constructor(private val run: ExecOperations) : DefaultTask() {
    @get:Internal abstract val core: DirectoryProperty
    @get:Internal abstract val ndk: DirectoryProperty
    @get:Internal abstract val api: Property<Int>
    @get:OutputDirectory abstract val folder: DirectoryProperty

    @TaskAction
    fun build() {
        val windows = File.separatorChar == '\\'
        val here = core.get().asFile
        val tools = ndk.dir("toolchains/llvm/prebuilt").get().asFile.listFiles().orEmpty().single().resolve("bin")
        fun tool(name: String) = tools.resolve(if (windows) "$name.exe" else name).path
        val built = here.resolve(System.getenv("CARGO_TARGET_DIR") ?: "target")
        val cargo = System.getenv("CARGO_HOME") ?: File(System.getProperty("user.home"), ".cargo").path
        for ((abi, target) in TARGETS) {
            val name = target.replace('-', '_')
            val system = "--target=$target${api.get()}"
            run.exec {
                workingDir = here
                if (windows && System.getenv("RUSTUP_TOOLCHAIN") == null) environment("RUSTUP_TOOLCHAIN", "stable-x86_64-pc-windows-msvc")
                environment("CC_$name", tool("clang"))
                environment("CFLAGS_$name", system)
                environment("AR_$name", tool("llvm-ar"))
                environment("CARGO_TARGET_${name.uppercase()}_LINKER", tool("clang"))
                // New phones have memory pages of 16 KB. The folders of this PC are nobody's business.
                environment(
                    "CARGO_ENCODED_RUSTFLAGS",
                    listOf(
                        "-Clink-arg=$system", "-Clink-arg=-Wl,-z,max-page-size=16384",
                        "--remap-path-prefix=$cargo=cargo", "--remap-path-prefix=${here.resolve("../../..").canonicalPath}=nodedesk",
                    ).joinToString("\u001f"),
                )
                commandLine("cargo", "build", "--release", "--locked", "--target", target)
            }
            built.resolve("$target/release/libnodedesk.so").copyTo(folder.file("$abi/libnodedesk.so").get().asFile, overwrite = true)
        }
    }

    companion object {
        val TARGETS = mapOf("arm64-v8a" to "aarch64-linux-android", "x86_64" to "x86_64-linux-android")
    }
}

androidComponents.onVariants { variant ->
    val name = variant.name.replaceFirstChar(Char::uppercase)
    val engine = tasks.register<Engine>("build${name}Engine") {
        core = rootProject.file("core")
        ndk = androidComponents.sdkComponents.ndkDirectory
        api = variant.minSdk.apiLevel
    }
    variant.sources.jniLibs?.addGeneratedSourceDirectory(engine, Engine::folder)
    val papers = tasks.register<Papers>("write${name}Papers") {
        licence = rootProject.file("../../LICENSE")
        script = rootProject.file("../../installer/licences.mjs")
        crates = rootProject.file("core/Cargo.lock")
        icons = file("icons.txt")
        val all = variant.runtimeConfiguration.incoming
        libraries = all.artifacts.resolvedArtifacts.map { artifacts ->
            artifacts.map { it.id.componentIdentifier }.filterIsInstance<ModuleComponentIdentifier>()
                .filter { it.group != "org.jspecify" } // notes for the compiler, not in the app
                .map { it.displayName }.distinct().sorted()
        }
        fromGoogle.from(all.artifactView { componentFilter { it is ModuleComponentIdentifier && it.group == Papers.SERVICES } }.files)
    }
    variant.sources.res?.addGeneratedSourceDirectory(papers, Papers::folder)
}

dependencies {
    implementation(platform(libs.compose.bom))
    implementation(libs.compose.material3)
    implementation(libs.activity.compose)
    implementation(libs.core.ktx)
    implementation(libs.window)
    implementation(libs.services.auth)
    testImplementation(libs.junit)
    testImplementation(libs.json)
}
