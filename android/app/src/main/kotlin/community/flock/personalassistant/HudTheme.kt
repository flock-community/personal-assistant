package community.flock.personalassistant

/**
 * The themes of the web client (client/src/ui/theme.ts), under the same keys. A theme only swaps colours: each is a
 * style in themes.xml that gives the colour roles of attrs.xml.
 */
enum class HudTheme(val key: String, val style: Int, val label: Int, val swatch: Int) {
    Jarvis("jarvis", R.style.Theme_Braindump, R.string.theme_jarvis, R.color.swatch_jarvis),
    Gilded("gilded", R.style.Theme_Braindump_Gilded, R.string.theme_gilded, R.color.swatch_gilded),
    CatppuccinMocha(
        "catppuccin-mocha",
        R.style.Theme_Braindump_CatppuccinMocha,
        R.string.theme_catppuccin_mocha,
        R.color.swatch_catppuccin_mocha,
    ),
    ;

    companion object {
        /** An unknown or missing value gives the default, Jarvis. */
        fun resolve(stored: String?): HudTheme = entries.firstOrNull { it.key == stored } ?: Jarvis
    }
}
