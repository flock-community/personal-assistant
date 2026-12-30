package community.flock.personalassistant

import org.junit.Assert.assertEquals
import org.junit.Test

class PhoneSettingsTest {
    @Test
    fun `the settings are one JSON object`() {
        val settings = PhoneSettings(
            address = "https://laptop.tailnet.ts.net",
            transcription = Transcription.PHONE,
            language = SpeechLanguage.ENGLISH,
            languages = listOf(SpeechLanguage.DUTCH to "Nederlands", SpeechLanguage.ENGLISH to "English"),
            speechPack = SpeechPack.NO_RECOGNISER,
            waiting = 2,
            refused = 0,
            untranscribed = 1,
            recording = false,
        )
        assertEquals(
            """{"address":"https://laptop.tailnet.ts.net","transcription":"phone","language":"en-US",""" +
                """"languages":[{"tag":"nl-NL","label":"Nederlands"},{"tag":"en-US","label":"English"}],""" +
                """"speechPack":"no_recogniser","waiting":2,"refused":0,"untranscribed":1,"recording":false,"storedIn":[]}""",
            settings.json(),
        )
    }

    @Test
    fun `no address and an unchecked pack are null`() {
        val json = PhoneSettings(null, Transcription.LAPTOP, SpeechLanguage.DUTCH, emptyList(), null, 0, 0, 0, true, listOf("a-1", "b-2")).json()
        assertEquals(
            """{"address":null,"transcription":"laptop","language":"nl-NL","languages":[],"speechPack":null,""" +
                """"waiting":0,"refused":0,"untranscribed":0,"recording":true,"storedIn":["a-1","b-2"]}""",
            json,
        )
    }

    @Test
    fun `text is escaped`() {
        assertEquals("\"a\\\"b\\\\c\\u000a\\u2028\"", PhoneSettings.quote("a\"b\\c\n "))
    }
}
