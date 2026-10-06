package community.flock.personalassistant.application.port.outbound

import community.flock.personalassistant.domain.hardware.Hardware

interface HardwareProbe {
    /** The machine's memory, or null when it could not be read. */
    fun detect(): Hardware?
}
