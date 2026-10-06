package community.flock.personalassistant.application.port.outbound

import community.flock.personalassistant.domain.hardware.CatalogModel

interface ModelCatalog {
    fun all(): List<CatalogModel>
}
