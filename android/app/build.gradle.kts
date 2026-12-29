plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.kotlin.serialization)
}

val generatedTonusAssetsDir = layout.buildDirectory.dir("generated/tonusAssets").get().asFile
val contractsDir = rootProject.projectDir.parentFile.resolve("contracts")

val syncTonusContracts = tasks.register<Sync>("syncTonusContracts") {
    from(contractsDir) {
        include("tunings_seed.json", "chords_seed.json", "rhythms_seed.json", "i18n/*.json")
    }
    into(generatedTonusAssetsDir)
}

val tonusAbiFilters = providers.gradleProperty("tonusAbiFilters")
    .orNull
    ?.split(",")
    ?.map { it.trim() }
    ?.filter { it.isNotEmpty() }
    ?: listOf("arm64-v8a", "x86_64")

android {
    namespace = "com.lixiaolai.tonus"
    compileSdk = 37

    defaultConfig {
        applicationId = "com.lixiaolai.tonus"
        minSdk = 28
        targetSdk = 37
        versionCode = 5
        versionName = "1.0.4"
        ndk {
            abiFilters += tonusAbiFilters
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro",
            )
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_21
        targetCompatibility = JavaVersion.VERSION_21
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    sourceSets.named("main") {
        assets.directories += generatedTonusAssetsDir.absolutePath
    }
}

tasks.named("preBuild") {
    dependsOn(syncTonusContracts)
}

dependencies {
    implementation(project(":tonus-core"))
    implementation(project(":audio-oboe"))

    implementation(platform(libs.compose.bom))
    implementation(libs.compose.ui)
    implementation(libs.compose.ui.graphics)
    implementation(libs.compose.foundation)
    implementation(libs.compose.material3)
    implementation(libs.compose.material.icons.extended)
    implementation(libs.compose.material3.adaptive)
    implementation(libs.compose.material3.adaptive.layout)
    implementation(libs.compose.material3.adaptive.navigation)
    implementation(libs.compose.material3.adaptive.navigation.suite)
    implementation(libs.androidx.navigation3.runtime)
    implementation(libs.androidx.navigation3.ui)
    implementation(libs.compose.ui.tooling.preview)
    implementation(libs.androidx.window)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.androidx.lifecycle.viewmodel.compose)
    implementation(libs.kotlinx.coroutines.android)

    debugImplementation(libs.compose.ui.tooling)
    testImplementation(libs.junit)
}
