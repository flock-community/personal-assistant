package community.flock.personalassistant.vault

import jakarta.annotation.PreDestroy
import org.springframework.boot.autoconfigure.condition.ConditionalOnProperty
import org.springframework.context.annotation.Configuration
import org.springframework.scheduling.annotation.EnableScheduling
import org.springframework.scheduling.annotation.Scheduled
import org.springframework.stereotype.Component
import org.springframework.web.bind.annotation.GetMapping
import org.springframework.web.bind.annotation.RestController
import javax.sql.DataSource

/** Set by [community.flock.personalassistant.main] once the vault is open; without it none of this exists. */
private const val ACTIVE = "personal-assistant.vault.active"

@Configuration
@EnableScheduling
@ConditionalOnProperty(ACTIVE)
class VaultConfiguration

/** Writes the working database back to the sealed file: every interval if it changed, and on shutdown. */
@Component
@ConditionalOnProperty(ACTIVE)
class VaultSealer(private val dataSource: DataSource) {
    // The pool has one connection (ADR 0016). Holding it keeps SQLite from writing while the file is read.
    private fun seal(force: Boolean) = dataSource.connection.use { checkNotNull(Vault.active).seal(force) }

    @Scheduled(fixedDelayString = "\${personal-assistant.vault.seal-interval:60s}")
    fun sealIfChanged() = seal(force = false)

    // Forced: the change check compares timestamps, and the last write must not depend on them.
    @PreDestroy
    fun sealOnShutdown() = seal(force = true)
}

/** Tells the client that the backend is up and the vault is open, which ends the unlock screen. */
@RestController
@ConditionalOnProperty(ACTIVE)
class VaultController {
    @GetMapping("/vault/status")
    fun status() = mapOf("state" to "unlocked")
}
