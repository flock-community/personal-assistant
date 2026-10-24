package community.flock.personalassistant

import community.flock.personalassistant.vault.UnlockGate
import community.flock.personalassistant.vault.Vault
import community.flock.wirespec.integration.spring.kotlin.configuration.EnableWirespecController
import org.springframework.boot.autoconfigure.SpringBootApplication
import org.springframework.boot.runApplication
import org.springframework.context.annotation.Bean
import java.net.InetSocketAddress
import java.nio.file.Path
import java.time.Clock

@SpringBootApplication
@EnableWirespecController
class Application {
    @Bean
    fun clock(): Clock = Clock.systemUTC()
}

fun main(args: Array<String>) {
    Vault.fromEnvironment()?.let(::unlock)
    runApplication<Application>(*args)
}

// With a vault the backend starts only once the passphrase has decrypted the database into memory (see UnlockGate).
private fun unlock(vault: Vault) {
    val address = InetSocketAddress(System.getenv("SERVER_ADDRESS") ?: "127.0.0.1", System.getenv("SERVER_PORT")?.toInt() ?: 8080)
    UnlockGate(vault, address, System.getenv("PERSONAL_ASSISTANT_STATIC_DIR")?.let(Path::of)).awaitUnlocked()
    Vault.active = vault
    System.setProperty("personal-assistant.db-path", vault.workingDb.toString())
    System.setProperty("personal-assistant.vault.active", "true")
}
