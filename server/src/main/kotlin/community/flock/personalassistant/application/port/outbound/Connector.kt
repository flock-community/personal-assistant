package community.flock.personalassistant.application.port.outbound

import community.flock.personalassistant.domain.connector.ConnectorTool

/**
 * An outside service the user connected (ADR 0020). Only the OutboundPort calls it, after an Approval and the Disclosure.
 * Connector adapters live in `adapter.outbound.connector`, the only package besides the model adapters that may reach the network.
 */
interface Connector {
    /** Lowercase letters, digits and dashes. Approvals and Disclosures name the Connector by it. */
    val name: String

    val tools: List<ConnectorTool>

    /** Sends one call of [tool] with the JSON [arguments] and returns the text the service answered with. */
    fun call(tool: String, arguments: String): String
}
