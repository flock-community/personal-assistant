package community.flock.personalassistant.domain.context

import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.collections.shouldContainExactly
import io.kotest.matchers.collections.shouldHaveSize
import kotlin.time.Duration.Companion.seconds

class ChunkingTest : FunSpec({
    val chars = TokenCounter { it.length }

    test("text within the limit is one chunk") {
        split("short text", 20, chars) shouldContainExactly listOf("short text")
    }

    test("paragraphs are packed together while they fit") {
        split("aaaa\n\nbbbb\n\ncccc", 10, chars) shouldContainExactly listOf("aaaa\n\nbbbb", "cccc")
    }

    test("a paragraph over the limit is split at sentence ends") {
        split("One two. Three four! Five six?", 20, chars) shouldContainExactly listOf("One two. Three four!", "Five six?")
    }

    test("a sentence over the limit is cut at the last space that fits") {
        split("one two three four", 9, chars) shouldContainExactly listOf("one two", "three", "four")
    }

    test("a word over the limit is cut at the limit") {
        split("abcdefghij", 4, chars) shouldContainExactly listOf("abcd", "efgh", "ij")
    }

    test("long text without whitespace is cut in linear passes").config(timeout = 2.seconds) {
        split("x".repeat(200_000), 2_000, chars) shouldHaveSize 100
    }
})
