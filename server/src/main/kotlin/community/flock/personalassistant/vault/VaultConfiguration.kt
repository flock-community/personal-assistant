package community.flock.personalassistant.vault

import jakarta.annotation.PreDestroy
import jakarta.servlet.FilterChain
import jakarta.servlet.http.HttpServletRequest
import jakarta.servlet.http.HttpServletResponse
import org.springframework.beans.factory.annotation.Value
import org.springframework.boot.ExitCodeGenerator
import org.springframework.boot.SpringApplication
import org.springframework.boot.autoconfigure.condition.ConditionalOnProperty
import org.springframework.context.ApplicationContext
import org.springframework.context.annotation.Bean
import org.springframework.context.annotation.Configuration
import org.springframework.http.HttpStatus
import org.springframework.scheduling.annotation.EnableScheduling
import org.springframework.scheduling.annotation.Scheduled
import org.springframework.stereotype.Component
import org.springframework.web.bind.annotation.GetMapping
import org.springframework.web.bind.annotation.PostMapping
import org.springframework.web.bind.annotation.ResponseStatus
import org.springframework.web.bind.annotation.RestController
import org.springframework.web.filter.OncePerRequestFilter
import java.time.Duration
import javax.sql.DataSource

/** Set by [community.flock.personalassistant.main] once the vault is open; without it none of this exists. */
private const val ACTIVE = "personal-assistant.vault.active"

@Configuration
@EnableScheduling
@ConditionalOnProperty(ACTIVE)
class VaultConfiguration {
    /** 0 turns the idle lock off. */
    @Bean
    fun idleTracker(@Value("\${personal-assistant.vault.idle-timeout:15m}") timeout: Duration) = IdleTracker(timeout)
}

/** Writes the working database back to the sealed file: every interval if it changed, and on shutdown. */
@Component
@ConditionalOnProperty(ACTIVE)
class VaultSealer(private val dataSource: DataSource) {
    // The pool has one connection (ADR 0016). Holding it keeps SQLite from writing while the file is read.
    private fun seal(force: Boolean) = dataSource.connection.use { checkNotNull(Vault.active).seal(force) }

    fun sealNow() = seal(force = true)

    @Scheduled(fixedDelayString = "\${personal-assistant.vault.seal-interval:60s}")
    fun sealIfChanged() = seal(force = false)

    // Forced: the change check compares timestamps, and the last write must not depend on them.
    @PreDestroy
    fun sealOnShutdown() = seal(force = true)
}

/** Seals the database and stops the backend, so the container restarts into the locked state. */
@Component
@ConditionalOnProperty(ACTIVE)
class VaultLocker(private val sealer: VaultSealer, private val idle: IdleTracker, private val context: ApplicationContext) {
    fun lock() {
        sealer.sealNow()
        // Later than the response that asked for this.
        Thread.startVirtualThread {
            Thread.sleep(200)
            System.exit(SpringApplication.exit(context, ExitCodeGenerator { 0 }))
        }
    }

    @Scheduled(fixedDelay = 30_000)
    fun lockWhenIdle() {
        if (idle.expired()) lock()
    }
}

/** Counts every request as activity except the client's own status check, which would keep an unattended app unlocked. */
@Component
@ConditionalOnProperty(ACTIVE)
class VaultActivityFilter(private val idle: IdleTracker) : OncePerRequestFilter() {
    override fun doFilterInternal(request: HttpServletRequest, response: HttpServletResponse, chain: FilterChain) {
        if (request.requestURI != "/vault/status") idle.touch()
        chain.doFilter(request, response)
    }
}

@RestController
@ConditionalOnProperty(ACTIVE)
class VaultController(private val locker: VaultLocker, private val idle: IdleTracker) {
    /** Ends the unlock screen. The client locks itself after the same idle time as the backend does. */
    @GetMapping("/vault/status")
    fun status() = mapOf("state" to "unlocked", "idleSeconds" to idle.timeout.seconds)

    @PostMapping("/vault/lock")
    @ResponseStatus(HttpStatus.ACCEPTED)
    fun lock() = locker.lock()
}
