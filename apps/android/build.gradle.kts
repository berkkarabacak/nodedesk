buildscript {
    dependencies {
        // The Android plugin brings its own, older Kotlin.
        classpath(libs.kotlin.gradle)
    }
}

plugins {
    alias(libs.plugins.android) apply false
    alias(libs.plugins.compose) apply false
}
