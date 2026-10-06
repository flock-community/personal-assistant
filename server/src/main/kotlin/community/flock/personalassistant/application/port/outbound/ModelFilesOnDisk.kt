package community.flock.personalassistant.application.port.outbound

import community.flock.personalassistant.domain.hardware.Weights

interface ModelFilesOnDisk {
    fun present(weights: Weights): Boolean
}
