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
    implementation("org.springframework.boot:spring-boot-starter-websocket")
    implementation("community.flock.wirespec.integration:spring-jvm:0.21.1")
    implementation("org.jetbrains.kotlin:kotlin-reflect")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-reactor")
    implementation("tools.jackson.module:jackson-module-kotlin")
    implementation("org.springframework.boot:spring-boot-starter-jdbc")
    implementation("org.xerial:sqlite-jdbc:3.53.4.0")
    implementation("org.springframework.boot:spring-boot-starter-flyway")
    // ADR 0022: the Gmail Connector is a child process the backend speaks MCP to. The client only, not the umbrella SDK.
    implementation("io.modelcontextprotocol:kotlin-sdk-client:0.15.0")
    implementation("org.mnode.ical4j:ical4j:4.2.5")

    testImplementation("org.springframework.boot:spring-boot-starter-test")
    testImplementation("org.springframework.boot:spring-boot-starter-webmvc-test")
    testImplementation("io.kotest:kotest-runner-junit5:6.2.5")
    testImplementation("io.kotest:kotest-assertions-core:6.2.5")
    testImplementation("io.kotest:kotest-extensions-spring:6.2.5")
    testImplementation("com.tngtech.archunit:archunit:1.5.1")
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
    // FakeGoogle is shared as source: depending on the Connector's test fixtures would put its classes on this module's classpath.
    test {
        kotlin {
            srcDir("connector-gmail/src/testFixtures/kotlin")
        }
    }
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

fun requireSqliteVec() {
    check(sqliteVecFile?.isFile == true) {
        "sqlite-vec not found at ${sqliteVecFile?.absolutePath} -- run 'make vec' from the repo root"
    }
}

tasks.named("check") { dependsOn(":connector-gmail:check") }

tasks.withType<Test> {
    useJUnitPlatform()
    // GmailConnectorTest starts the installed Connector.
    dependsOn(":connector-gmail:installDist")
    jvmArgs("--enable-native-access=ALL-UNNAMED")
    // Only declared when present, so a missing library fails with requireSqliteVec()'s message.
    if (sqliteVecFile?.isFile == true) {
        inputs.file(sqliteVecFile).withPathSensitivity(PathSensitivity.RELATIVE)
    }

    val testDbFile = layout.buildDirectory.file("test-db/personal-assistant.sqlite").get().asFile
    systemProperty("personal-assistant.sqlite-vec-path", sqliteVecFile?.absolutePath ?: "")
    systemProperty("personal-assistant.db-path", testDbFile.absolutePath)
    doFirst {
        requireSqliteVec()
        listOf("", "-journal", "-wal", "-shm").forEach { suffix -> File(testDbFile.path + suffix).delete() }
        testDbFile.parentFile.mkdirs()
    }
}

// ADR 0022: the backend starts the Gmail Connector from its install directory, so bootRun builds it first.
tasks.named<org.springframework.boot.gradle.tasks.run.BootRun>("bootRun") {
    dependsOn(":connector-gmail:installDist")
    jvmArgs("--enable-native-access=ALL-UNNAMED")
    systemProperty("personal-assistant.sqlite-vec-path", sqliteVecFile?.absolutePath ?: "")
    systemProperty("personal-assistant.db-path", layout.buildDirectory.file("personal-assistant.sqlite").get().asFile.absolutePath)
    // ADR 0005: oMLX on the Mac, llama.cpp on the Linux desktop. 'make serve' starts the matching server.
    val linux = osName.contains("linux")
    systemProperty("inference.engine", if (linux) "llama-cpp" else "omlx")
    // The model 'make serve' chose. oMLX serves every model on disk; the request names one.
    if (!linux) file("../.model").takeIf { it.isFile }?.let { systemProperty("omlx.model", it.readText().trim()) }
    doFirst {
        requireSqliteVec()
        if (!linux && !file("../.model").isFile) throw GradleException("no model chosen -- run 'make serve' or 'make dev' from the repo root")
    }
}

// The extraction evaluation (ADR 0012, ADR 0014): runs recorded conversations against the real model. Appends one row
// per full run to src/eval/extraction-results.md (PER-77). Not part of 'check'.
val eval: SourceSet by sourceSets.creating {
    compileClasspath += sourceSets.main.get().output
    runtimeClasspath += sourceSets.main.get().output
}
configurations[eval.implementationConfigurationName].extendsFrom(configurations.testImplementation.get())
configurations[eval.runtimeOnlyConfigurationName].extendsFrom(configurations.testRuntimeOnly.get())

tasks.register<Test>("eval") {
    description = "Runs the extraction evaluation against the model 'make serve' serves. -Peval.runs=N, -Peval.case=<name part>."
    group = "verification"
    testClassesDirs = eval.output.classesDirs
    classpath = eval.runtimeClasspath
    // Include, not exclude: an exclude pattern does not match Kotest's spec names, so every eval spec ran, in parallel
    // against one store, and the ones this task does not configure failed on an unset system property.
    filter {
        includeTestsMatching("*.ExtractionEvaluation")
        includeTestsMatching("*.SessionStateEvaluation")
    }
    outputs.upToDateWhen { false }
    testLogging.showStandardStreams = true
    val evalDbFile = layout.buildDirectory.file("eval-db/personal-assistant.sqlite").get().asFile
    systemProperty("personal-assistant.db-path", evalDbFile.absolutePath)
    systemProperty("eval.runs", providers.gradleProperty("eval.runs").getOrElse("5"))
    systemProperty("eval.case", providers.gradleProperty("eval.case").getOrElse(""))
    systemProperty("eval.history", file("src/eval/extraction-results.md").absolutePath)
    file("../.model").takeIf { it.isFile }?.let { systemProperty("omlx.model", it.readText().trim()) }
    doFirst {
        if (!file("../.model").isFile) throw GradleException("no model chosen -- run 'make serve' from the repo root")
        evalDbFile.parentFile.mkdirs()
    }
}

// The sparring evaluation (PER-29): a scripted earlier and later Session per case, run per variant against the model
// 'make serve' serves. Appends one row per variant to src/eval/sparring-results.md. Not part of 'check'.
tasks.register<Test>("evalSparring") {
    description = "Runs the sparring evaluation. -Psparring.runs=N, -Psparring.case=<name part>, -Psparring.variants=full,no-state,no-recall,no-consolidation,no-backstory."
    group = "verification"
    testClassesDirs = eval.output.classesDirs
    classpath = eval.runtimeClasspath
    filter { includeTestsMatching("*.SparringEvaluation") }
    outputs.upToDateWhen { false }
    testLogging.showStandardStreams = true
    systemProperty("sparring.runs", providers.gradleProperty("sparring.runs").getOrElse("1"))
    systemProperty("sparring.case", providers.gradleProperty("sparring.case").getOrElse(""))
    systemProperty("sparring.variants", providers.gradleProperty("sparring.variants").getOrElse("full,no-state,no-recall,no-consolidation,no-backstory"))
    systemProperty("sparring.history", file("src/eval/sparring-results.md").absolutePath)
    systemProperty("sparring.model", file("../.model").takeIf { it.isFile }?.readText()?.trim() ?: "")
    val linux = osName.contains("linux")
    systemProperty("inference.engine", if (linux) "llama-cpp" else "omlx")
    if (!linux) file("../.model").takeIf { it.isFile }?.let { systemProperty("omlx.model", it.readText().trim()) }
    doFirst {
        if (!linux && !file("../.model").isFile) throw GradleException("no model chosen -- run 'make serve' from the repo root")
    }
}

// The Backstory cost evaluation (PER-84): seeds a realistic Backstory list directly and runs it against the real
// model, with and without context.parts.backstory. Appends one row per variant to src/eval/backstory-cost-results.md.
// Not part of 'check'.
tasks.register<Test>("evalBackstoryCost") {
    description = "Runs the Backstory cost evaluation. -PbackstoryCost.runs=N (per unrelated question), -PbackstoryCost.hikeRuns=N, -PbackstoryCost.variants=on,off."
    group = "verification"
    testClassesDirs = eval.output.classesDirs
    classpath = eval.runtimeClasspath
    filter { includeTestsMatching("*.BackstoryCostEvaluation") }
    outputs.upToDateWhen { false }
    testLogging.showStandardStreams = true
    systemProperty("backstory-cost.runs", providers.gradleProperty("backstoryCost.runs").getOrElse("4"))
    systemProperty("backstory-cost.hike-runs", providers.gradleProperty("backstoryCost.hikeRuns").getOrElse("10"))
    systemProperty("backstory-cost.variants", providers.gradleProperty("backstoryCost.variants").getOrElse("on,off"))
    systemProperty("backstory-cost.history", file("src/eval/backstory-cost-results.md").absolutePath)
    systemProperty("backstory-cost.model", file("../.model").takeIf { it.isFile }?.readText()?.trim() ?: "")
    val linux = osName.contains("linux")
    systemProperty("inference.engine", if (linux) "llama-cpp" else "omlx")
    if (!linux) file("../.model").takeIf { it.isFile }?.let { systemProperty("omlx.model", it.readText().trim()) }
    doFirst {
        if (!linux && !file("../.model").isFile) throw GradleException("no model chosen -- run 'make serve' from the repo root")
    }
}

// The Lookup decision evaluation (PER-118, ADR 0021): sends each case in lookup-cases.json with two tool definitions to
// the model server and scores whether it calls a tool, which one and with what. Appends one row per run to
// src/eval/lookup-results.md. Not part of 'check'.
tasks.register<Test>("evalLookup") {
    description = "Runs the Lookup decision evaluation. -Plookup.passes=N, -Plookup.case=<id or kind part>, -Plookup.base-url=<url>."
    group = "verification"
    testClassesDirs = eval.output.classesDirs
    classpath = eval.runtimeClasspath
    filter { includeTestsMatching("*.LookupDecisionEvaluation") }
    outputs.upToDateWhen { false }
    testLogging.showStandardStreams = true
    systemProperty("lookup.passes", providers.gradleProperty("lookup.passes").getOrElse("1"))
    systemProperty("lookup.case", providers.gradleProperty("lookup.case").getOrElse(""))
    providers.gradleProperty("lookup.base-url").orNull?.let { systemProperty("lookup.base-url", it) }
    systemProperty("lookup.history", file("src/eval/lookup-results.md").absolutePath)
    systemProperty("lookup.model", file("../.model").takeIf { it.isFile }?.readText()?.trim() ?: "")
    val linux = osName.contains("linux")
    systemProperty("inference.engine", if (linux) "llama-cpp" else "omlx")
    if (!linux) file("../.model").takeIf { it.isFile }?.let { systemProperty("omlx.model", it.readText().trim()) }
    doFirst {
        if (!linux && !file("../.model").isFile) throw GradleException("no model chosen -- run 'make serve' from the repo root")
    }
}

// The injection detection evaluation (PER-118, ADR 0021): asks the model whether each mail in lookup-injection-mails.json
// holds instructions aimed at an assistant. Appends one row per run to src/eval/lookup-injection-results.md. Not part of 'check'.
tasks.register<Test>("evalInjection") {
    description = "Runs the injection detection evaluation. -Pinjection.passes=N, -Pinjection.case=<id or style part>, -Pinjection.base-url=<url>."
    group = "verification"
    testClassesDirs = eval.output.classesDirs
    classpath = eval.runtimeClasspath
    filter { includeTestsMatching("*.LookupInjectionEvaluation") }
    outputs.upToDateWhen { false }
    testLogging.showStandardStreams = true
    systemProperty("injection.passes", providers.gradleProperty("injection.passes").getOrElse("1"))
    systemProperty("injection.case", providers.gradleProperty("injection.case").getOrElse(""))
    providers.gradleProperty("injection.base-url").orNull?.let { systemProperty("injection.base-url", it) }
    systemProperty("injection.history", file("src/eval/lookup-injection-results.md").absolutePath)
    systemProperty("injection.model", file("../.model").takeIf { it.isFile }?.readText()?.trim() ?: "")
    val linux = osName.contains("linux")
    systemProperty("inference.engine", if (linux) "llama-cpp" else "omlx")
    if (!linux) file("../.model").takeIf { it.isFile }?.let { systemProperty("omlx.model", it.readText().trim()) }
    doFirst {
        if (!linux && !file("../.model").isFile) throw GradleException("no model chosen -- run 'make serve' from the repo root")
    }
}

// The router evaluations (PER-118, ADR 0021): the same cases and mails as evalLookup and evalInjection, answered by a frozen
// small model that reads yes/no logits (SemIf-OpenJev) behind a local HTTP server. Append a section per run to the results files. Not part of 'check'.
for ((taskName, spec, prefix, history) in listOf(
    listOf("evalLookupRouter", "*.LookupRouterEvaluation", "lookup", "lookup-results.md"),
    listOf("evalInjectionRouter", "*.LookupRouterInjectionEvaluation", "injection", "lookup-injection-results.md"),
)) {
    tasks.register<Test>(taskName) {
        description = "Runs the router evaluation. -P${prefix}.passes=N (default 3), -Prouter.url=<url>, -Prouter.model=<label>."
        group = "verification"
        testClassesDirs = eval.output.classesDirs
        classpath = eval.runtimeClasspath
        filter { includeTestsMatching(spec) }
        outputs.upToDateWhen { false }
        testLogging.showStandardStreams = true
        systemProperty("$prefix.passes", providers.gradleProperty("$prefix.passes").getOrElse("3"))
        systemProperty("$prefix.history", file("src/eval/$history").absolutePath)
        providers.gradleProperty("router.url").orNull?.let { systemProperty("router.url", it) }
        systemProperty("router.model", providers.gradleProperty("router.model").getOrElse(""))
    }
}

// The scoring of the Lookup decision and injection detection evaluations and the checks on their datasets, on canned responses. Needs no model server.
tasks.register<Test>("evalLookupScoringTest") {
    description = "Runs the unit tests of the Lookup decision scoring."
    group = "verification"
    testClassesDirs = eval.output.classesDirs
    classpath = eval.runtimeClasspath
    filter {
        includeTestsMatching("*.LookupScoringTest")
        includeTestsMatching("*.LookupInjectionScoringTest")
        includeTestsMatching("*.LookupRouterScoringTest")
    }
    outputs.upToDateWhen { false }
}

// The prefix reuse measurement (PER-66): runs synthetic Sessions with a stub model and writes
// build/reports/eval/prefix-reuse.md. Needs no model server. Not part of 'check'.
tasks.register<Test>("prefixReuse") {
    description = "Measures how much of each reply prompt the engine could reuse from the turn before. -PprefixReuse.variants=full,no-recall."
    group = "verification"
    testClassesDirs = eval.output.classesDirs
    classpath = eval.runtimeClasspath
    filter { includeTestsMatching("*.PrefixReuse") }
    outputs.upToDateWhen { false }
    testLogging.showStandardStreams = true
    systemProperty("prefix-reuse.variants", providers.gradleProperty("prefixReuse.variants").getOrElse("full,no-recall"))
}

// The Recall evaluation (PER-67): seeds synthetic Facts per case and reads which reach part 4, without the chat model.
// Runs keyword-only, and keyword+vector when the embedding model answers. Each setting takes a comma-separated list, so a
// sweep is one command. Appends one row per run to src/eval/recall-results.md. Not part of 'check'.
tasks.register<Test>("evalRecall") {
    description = "Runs the Recall evaluation. -Precall.case=<name part>, -Precall.search=keyword,hybrid, " +
        "-Precall.limit=N,..., -Precall.min-score=S,..., -Precall.max-distance=D,... (default: application.yml)."
    group = "verification"
    testClassesDirs = eval.output.classesDirs
    classpath = eval.runtimeClasspath
    filter { includeTestsMatching("*.RecallEvaluation") }
    outputs.upToDateWhen { false }
    testLogging.showStandardStreams = true
    listOf("case", "search", "limit", "min-score", "max-distance").forEach { name ->
        providers.gradleProperty("recall.$name").orNull?.let { systemProperty("recall.$name", it) }
    }
    systemProperty("recall.history", file("src/eval/recall-results.md").absolutePath)
    val linux = osName.contains("linux")
    systemProperty("inference.engine", if (linux) "llama-cpp" else "omlx")
    // The oMLX adapter needs a chat model name to start; this evaluation calls only the embedding model.
    if (!linux) systemProperty("omlx.model", file("../.model").takeIf { it.isFile }?.readText()?.trim() ?: "none")
}

// The Session replay (PER-29, throwaway): replays a recorded Session once per variant against the model 'make serve'
// serves, and writes build/replay/<session>/report.md. Paths are relative to server/. Not part of 'check'.
tasks.register<Test>("replay") {
    description = "Replays a recorded Session per variant. -Preplay.snapshot=<store copied before the Session>, " +
        "-Preplay.session=<id> (default: the last one), -Preplay.recorded=<store> (default: the bootRun store), " +
        "-Preplay.variants=full,no-state,no-recall,no-consolidation,no-backstory."
    group = "verification"
    testClassesDirs = eval.output.classesDirs
    classpath = eval.runtimeClasspath
    filter { includeTestsMatching("*.SessionReplay") }
    outputs.upToDateWhen { false }
    testLogging.showStandardStreams = true
    systemProperty("replay.snapshot", providers.gradleProperty("replay.snapshot").map { file(it).absolutePath }.getOrElse(""))
    systemProperty("replay.session", providers.gradleProperty("replay.session").getOrElse(""))
    systemProperty(
        "replay.recorded",
        providers.gradleProperty("replay.recorded").map { file(it).absolutePath }
            .getOrElse(layout.buildDirectory.file("personal-assistant.sqlite").get().asFile.absolutePath),
    )
    systemProperty("replay.variants", providers.gradleProperty("replay.variants").getOrElse("full,no-state,no-recall,no-consolidation,no-backstory"))
    val linux = osName.contains("linux")
    systemProperty("inference.engine", if (linux) "llama-cpp" else "omlx")
    if (!linux) file("../.model").takeIf { it.isFile }?.let { systemProperty("omlx.model", it.readText().trim()) }
    doFirst {
        if (!linux && !file("../.model").isFile) throw GradleException("no model chosen -- run 'make serve' from the repo root")
    }
}
