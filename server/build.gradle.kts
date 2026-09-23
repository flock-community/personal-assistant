import community.flock.wirespec.integration.spring.extension.SpringMappingAnnotationsExtension
import community.flock.wirespec.plugin.Language
import community.flock.wirespec.plugin.gradle.CompileWirespecTask
import org.gradle.api.tasks.PathSensitivity
import org.jetbrains.kotlin.gradle.tasks.KotlinCompile

plugins {
    kotlin("jvm") version "2.4.20"
    kotlin("plugin.spring") version "2.4.20"
    id("org.springframework.boot") version "4.1.1"
    id("io.spring.dependency-management") version "1.1.7"
    id("community.flock.wirespec.plugin.gradle") version "0.21.1"
}

group = "community.flock"

kotlin {
    jvmToolchain(25)
    compilerOptions {
        freeCompilerArgs.add("-Xjsr305=strict")
    }
}

repositories {
    mavenCentral()
}

buildscript {
    dependencies {
        classpath("community.flock.wirespec.integration:spring-jvm:0.21.1")
    }
}

dependencies {
    implementation("org.springframework.boot:spring-boot-starter-webmvc")
    implementation("org.springframework.boot:spring-boot-starter-restclient")
    implementation("community.flock.wirespec.integration:spring-jvm:0.21.1")
    implementation("org.jetbrains.kotlin:kotlin-reflect")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-reactor")
    implementation("tools.jackson.module:jackson-module-kotlin")
    implementation("org.xerial:sqlite-jdbc:3.53.4.0")

    testImplementation("org.springframework.boot:spring-boot-starter-test")
    testImplementation("org.springframework.boot:spring-boot-starter-webmvc-test")
    testImplementation("io.kotest:kotest-runner-junit5:6.2.5")
    testImplementation("io.kotest:kotest-assertions-core:6.2.5")
    testImplementation("io.kotest:kotest-extensions-spring:6.2.5")
    testRuntimeOnly("org.junit.platform:junit-platform-launcher")
}

val wirespecKotlin = tasks.register<CompileWirespecTask>("wirespec-kotlin") {
    input = layout.projectDirectory.dir("src/main/wirespec")
    output = layout.buildDirectory.dir("generated")
    packageName = "community.flock.personalassistant.api"
    languages = listOf(Language.Kotlin)
    extensionClasses = listOf(SpringMappingAnnotationsExtension::class.java)
}

sourceSets {
    main {
        kotlin {
            srcDir(wirespecKotlin)
        }
    }
}

val osName = System.getProperty("os.name").lowercase()
val osArch = System.getProperty("os.arch").lowercase()

val sqliteVecPlatform = when {
    osName.contains("mac") && (osArch.contains("aarch64") || osArch.contains("arm")) -> "darwin-arm64" to "dylib"
    osName.contains("linux") && (osArch.contains("amd64") || osArch.contains("x86_64")) -> "linux-x86_64" to "so"
    else -> null
}

val sqliteVecFile = sqliteVecPlatform?.let { (platform, ext) ->
    file("../vendor/sqlite-vec/$platform/vec0.$ext")
}

tasks.withType<Test> {
    useJUnitPlatform()
    jvmArgs("--enable-native-access=ALL-UNNAMED")
    systemProperty("sqliteVec.path", sqliteVecFile?.absolutePath ?: "")
    // Declared as an input so a missing or changed library invalidates the UP-TO-DATE
    // cache instead of letting a stale green result hide it.
    sqliteVecFile?.let { inputs.file(it).withPathSensitivity(PathSensitivity.RELATIVE) }
}
