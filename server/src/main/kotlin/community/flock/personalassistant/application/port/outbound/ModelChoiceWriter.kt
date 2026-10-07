package community.flock.personalassistant.application.port.outbound

/** Where the chosen chat model is kept, so make and the next start serve it too. */
interface ModelChoiceWriter {
    /** False when nowhere is configured to keep the choice, so a switch cannot be saved. */
    val available: Boolean

    fun save(serveName: String)
}
