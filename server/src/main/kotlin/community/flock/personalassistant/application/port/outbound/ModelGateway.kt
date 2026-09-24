package community.flock.personalassistant.application.port.outbound

import community.flock.personalassistant.domain.context.Context

interface ModelGateway {
    fun reply(context: Context): String
}
