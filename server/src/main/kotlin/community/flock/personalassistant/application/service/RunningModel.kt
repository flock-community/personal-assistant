package community.flock.personalassistant.application.service

/** The chat model requests go to. Read per request, so a reply in progress finishes on the model it started with. */
class RunningModel(initial: String?) {
    @Volatile
    var name: String? = initial
        private set

    fun switchTo(serveName: String) {
        name = serveName
    }
}
