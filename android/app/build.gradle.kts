import java.util.Properties

plugins { id("com.android.application") }

// The signing key lives outside this repo. local.properties says where: ronin.signing=/path/to/signing.properties
// Without it, the build is signed with the debug key of the computer it is made on.
val local = Properties().apply { rootProject.file("local.properties").takeIf { it.exists() }?.inputStream()?.use { load(it) } }
val signing = local.getProperty("ronin.signing")?.let { path -> Properties().apply { file(path).inputStream().use { load(it) } } }

android {
    namespace = "ronin.phone"
    compileSdk { version = release(37) { minorApiLevel = 2 } }
    defaultConfig { applicationId = "local.ronin.remote"; minSdk = 29; targetSdk = 36; versionCode = 2; versionName = "0.2" }
    signingConfigs {
        if (signing != null) create("own") {
            storeFile = file(signing.getProperty("file")); storePassword = signing.getProperty("password"); keyAlias = signing.getProperty("alias"); keyPassword = signing.getProperty("password")
        }
    }
    buildTypes {
        release {
            isMinifyEnabled = true; isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
            signingConfig = signingConfigs.findByName("own") ?: signingConfigs.getByName("debug")
        }
    }
    buildFeatures { buildConfig = true }
    compileOptions { sourceCompatibility = JavaVersion.VERSION_17; targetCompatibility = JavaVersion.VERSION_17 }
}
