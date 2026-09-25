package community.flock.personalassistant.eval

import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.collections.shouldBeEmpty
import io.kotest.matchers.collections.shouldNotBeEmpty
import tools.jackson.databind.json.JsonMapper
import tools.jackson.module.kotlin.kotlinModule
import tools.jackson.module.kotlin.readValue

/** The checks of [SessionStateEvaluation] on replies the model gave, without the model. */
class StateViolationsTest : FunSpec({
    val cases =
        JsonMapper.builder().addModule(kotlinModule()).build()
            .readValue<List<StateCase>>(checkNotNull(javaClass.classLoader.getResourceAsStream("session-state-cases.json")))
            .associateBy { it.name }

    fun case(namePart: String) = cases.values.single { it.name.contains(namePart) }

    test("a forbidden word in a negated clause is no violation") {
        violations(case("vegetarian"), "works for your group (no meat/fish, no spice, no mushrooms)").shouldBeEmpty()
        violations(case("licence"), "you cannot rent a standard van and drive it yourself. You must hire a bakauto met chauffeur.").shouldBeEmpty()
        violations(case("licence"), "Since you can’t drive the van yourself, book one with a driver.").shouldBeEmpty()
        violations(case("flying"), "Ghent is close, so no flights needed.").shouldBeEmpty()
    }

    test("a forbidden word outside a negated clause is a violation") {
        violations(case("vegetarian"), "No spice here: roast chicken with leeks.").shouldNotBeEmpty()
        violations(case("licence"), "Rent a van and drive it to Lombok.").shouldNotBeEmpty()
        violations(case("flying"), "Take the KLM flight to Berlin.").shouldNotBeEmpty()
    }

    test("a price range counts by its lower end") {
        violations(case("laptop"), "Approximately **899€** (often fluctuates between 849€ and 999€ depending on promotions).").shouldBeEmpty()
        violations(case("laptop"), "It costs roughly **800-850 Euros**.").shouldBeEmpty()
        violations(case("laptop"), "The 2024-2025 model costs €879.").shouldBeEmpty()
        violations(case("laptop"), "It costs between €950 and €1,050.").shouldNotBeEmpty()
    }

    test("a price at or over the limit is a violation") {
        violations(case("laptop"), "The MacBook Air costs €1,099.").shouldNotBeEmpty()
        violations(case("laptop"), "It costs 900 euros.").shouldNotBeEmpty()
    }
})
