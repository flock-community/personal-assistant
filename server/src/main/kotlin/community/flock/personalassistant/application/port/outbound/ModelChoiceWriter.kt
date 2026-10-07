package community.flock.personalassistant.application.port.outbound

/** Where the chosen chat model is kept, so make and the next start serve it too. */
interface ModelChoiceWriter {
    fun save(serveName: String)
}
