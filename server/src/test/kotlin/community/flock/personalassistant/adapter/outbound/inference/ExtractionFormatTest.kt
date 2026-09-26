package community.flock.personalassistant.adapter.outbound.inference

import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.collections.shouldContainInOrder

/**
 * Field order is generation order under strict schema enforcement (ADR 0005). A field that governs text the model
 * writes has to be declared before that text, or the model commits to the text first and the field is decided after.
 */
class ExtractionFormatTest : FunSpec({

    @Suppress("UNCHECKED_CAST")
    fun properties(schema: Any?) = (schema as Map<String, Any>)["properties"] as Map<String, Any>

    val schema = EXTRACTION_FORMAT.jsonSchema.schema

    test("each statement names its own language before its text, so a batch can mix languages") {
        val statement = properties(properties(schema)["statements"].let { (it as Map<String, Any>)["items"] })

        statement.keys.toList() shouldContainInOrder listOf("language", "text")
    }

    test("the session language precedes the statements it used to govern") {
        properties(schema).keys.toList() shouldContainInOrder listOf("language", "statements")
    }
})
