plugins {
    kotlin("jvm")
    application
    `java-test-fixtures`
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

dependencies {
    implementation("io.modelcontextprotocol:kotlin-sdk:0.15.0")
    implementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.9.0")

    testFixturesImplementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.9.0")

    testImplementation("io.kotest:kotest-runner-junit5:6.2.5")
    testImplementation("io.kotest:kotest-assertions-core:6.2.5")
    testImplementation("com.tngtech.archunit:archunit:1.5.1")
    testRuntimeOnly("org.junit.platform:junit-platform-launcher")
}

application {
    mainClass = "community.flock.personalassistant.connector.gmail.ConnectorMainKt"
    applicationName = "connector-gmail"
}

// The one-time OAuth consent flow (ADR 0022): build/install/connector-gmail/bin/gmail-consent
tasks.register<CreateStartScripts>("consentScripts") {
    mainClass = "community.flock.personalassistant.connector.gmail.ConsentMainKt"
    applicationName = "gmail-consent"
    outputDir = layout.buildDirectory.dir("consent-scripts").get().asFile
    classpath = tasks.startScripts.get().classpath
}

distributions.main {
    contents {
        from(tasks.named("consentScripts")) { into("bin") }
    }
}

tasks.test {
    useJUnitPlatform()
    jvmArgs("--enable-native-access=ALL-UNNAMED")
}
