import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
}

android {
    namespace = "com.dodocad.app"
    compileSdk {
        version = release(37) {
            minorApiLevel = 1
        }
    }
    ndkVersion = "29.0.14206865"

    defaultConfig {
        applicationId = "com.dodocad.app"
        // scripts/build-android-rust.sh가 이 값을 NDK API 수준으로 읽는다.
        minSdk = 26
        targetSdk = 37
        versionCode = 11
        versionName = "0.10.0"
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        ndk {
            abiFilters += listOf("arm64-v8a", "x86_64")
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
        }
        create("internal") {
            initWith(getByName("release"))
            signingConfig = signingConfigs.getByName("debug")
            matchingFallbacks += listOf("release")
            versionNameSuffix = "-internal"
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        compose = true
    }
}

kotlin {
    compilerOptions {
        jvmTarget = JvmTarget.JVM_17
    }
}

// 네이티브 라이브러리 없이 만든 APK는 실행 즉시 종료되므로 빌드에서 막는다.
val checkNativeLibraries = tasks.register("checkNativeLibraries") {
    val libraries = listOf("arm64-v8a", "x86_64").map {
        layout.projectDirectory.file("src/main/jniLibs/$it/libdodo_android_bridge.so").asFile
    }
    doLast {
        val missing = libraries.filterNot { it.exists() }
        if (missing.isNotEmpty()) {
            throw GradleException("먼저 scripts/build-android-rust.sh를 실행하세요. 없는 파일: $missing")
        }
    }
}

tasks.configureEach {
    if (name.startsWith("merge") && name.endsWith("NativeLibs") && !name.contains("Test")) {
        dependsOn(checkNativeLibraries)
    }
}

dependencies {
    implementation(libs.androidx.core)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.androidx.lifecycle.viewmodel.compose)
    implementation(platform(libs.compose.bom))
    implementation(libs.compose.ui)
    implementation(libs.compose.foundation)
    implementation(libs.compose.material3)

    testImplementation(libs.junit)
    // 로컬 단위 테스트에서는 android.jar의 org.json이 빈 껍데기라 실제 구현을 쓴다.
    testImplementation(libs.json)
    androidTestImplementation(libs.androidx.test.junit)
    androidTestImplementation(libs.androidx.test.runner)
}
