package community.flock.personalassistant.domain.recall

import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.collections.shouldBeEmpty
import io.kotest.matchers.collections.shouldContainExactly

class ReciprocalRankFusionTest : FunSpec({
    test("an item in both lists ranks above items in one list") {
        fuse(listOf(listOf("a", "b"), listOf("c", "b")), limit = 10) shouldContainExactly listOf("b", "a", "c")
    }

    test("at equal scores, the item from the earlier list ranks first") {
        fuse(listOf(listOf("keyword"), listOf("vector")), limit = 10) shouldContainExactly listOf("keyword", "vector")
    }

    test("a higher rank in one list beats a lower rank in the other") {
        fuse(listOf(listOf("a", "b", "c"), listOf("d")), limit = 10) shouldContainExactly listOf("a", "d", "b", "c")
    }

    test("the result has at most limit items") {
        fuse(listOf(listOf("a", "b", "c"), listOf("d", "e")), limit = 2) shouldContainExactly listOf("a", "d")
    }

    test("no lists give nothing") {
        fuse(emptyList<List<String>>(), limit = 10).shouldBeEmpty()
    }
})
