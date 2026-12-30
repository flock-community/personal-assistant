package community.flock.personalassistant

/**
 * A colour role of the HUD: a `--color-*` token of the web client (client/src/ui/app.css), under the token's name.
 * [jarvis] is the colour of the client's default theme, as ARGB: what the app draws with until a client has told it its
 * look, as on a lock screen before the first visit.
 */
enum class Role(val key: String, val jarvis: Long) {
    Page("page", 0xFF03070D),
    Panel("panel", 0xFF071423),

    /** The header, over the grid. */
    Chrome("chrome", 0xE0040C16),
    Ink("ink", 0xFFD6F1FF),
    Muted("muted", 0xFF86A9BE),
    Line("line", 0x474FD8FF),
    LineSoft("line-soft", 0x214FD8FF),
    Accent("accent", 0xFF4FD8FF),
    AccentStrong("accent-strong", 0xFFA8ECFF),
    OnAccent("on-accent", 0xFF01131C),
    Core("core", 0xFFEFFCFF),
    Glow("glow", 0x594FD8FF),

    /** The corner brackets of a frame. */
    Frame("frame", 0xFF4FD8FF),

    /** The reactor's rings, and the light of its core and halo. */
    Reactor("reactor", 0xFF4FD8FF),
    Light("light", 0xFF4FD8FF),

    /** The state word under the reactor. */
    Caption("reactor-caption", 0xFF4FD8FF),

    /** Amber: a voice note waits. Red: danger. */
    Pending("pending", 0xFFFFB547),
    Danger("danger", 0xFFFF5B6B),
    Vignette("vignette", 0xCC000000),
    ;

    companion object {
        fun of(key: String?): Role? = entries.firstOrNull { it.key == key }
    }
}

/**
 * The colours the app draws with: the look of the web client, which the client sends over the bridge (ADR 0044) and
 * the app keeps, so the Voice notes view wears the client's theme without knowing any theme. A role the client did not
 * send has the default theme's colour.
 */
class Palette private constructor(private val colors: Map<Role, Int>) {
    operator fun get(role: Role): Int = colors[role] ?: role.jarvis.toInt()

    /** A light page: the system bars then take dark icons. */
    val light: Boolean
        get() {
            val page = this[Role.Page]
            val luminance = 0.2126 * (page shr 16 and 0xFF) + 0.7152 * (page shr 8 and 0xFF) + 0.0722 * (page and 0xFF)
            return luminance > 127.5
        }

    /** The palette as the settings keep it: `role=#rrggbbaa`, one per role. */
    fun stored(): String = Role.entries.joinToString(";") { "${it.key}=${css(this[it])}" }

    override fun equals(other: Any?): Boolean = other is Palette && Role.entries.all { this[it] == other[it] }

    override fun hashCode(): Int = Role.entries.map { this[it] }.hashCode()

    companion object {
        val Default = Palette(emptyMap())

        /** The colours the client sent, by token name, each `#rrggbbaa`. One the app cannot read keeps its default. */
        fun of(css: Map<String, String>): Palette =
            Palette(buildMap { for ((key, value) in css) put(Role.of(key) ?: continue, argb(value) ?: continue) })

        fun stored(text: String?): Palette =
            of(text.orEmpty().split(';').filter { '=' in it }.associate { it.substringBefore('=') to it.substringAfter('=') })

        /** CSS writes alpha last (`#rrggbbaa`), Android first. */
        fun argb(css: String): Int? {
            val hex = css.trim().removePrefix("#")
            if (hex.length != 8 || css.trim().firstOrNull() != '#') return null
            val rgba = hex.toLongOrNull(16) ?: return null
            return ((rgba and 0xFF) shl 24 or (rgba shr 8)).toInt()
        }

        fun css(argb: Int): String = "#%06x%02x".format(argb and 0xFFFFFF, argb ushr 24)
    }
}
