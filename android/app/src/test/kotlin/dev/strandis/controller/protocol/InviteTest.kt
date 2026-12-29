package dev.strandis.controller.protocol

import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class InviteTest {
    private val doc = Fixtures.jsonObject("golden/invites.json")

    @Test
    fun validInvitesParseAndFormat() {
        val valid = doc["valid"] as JsonArray
        assertEquals(9, valid.size)
        for (element in valid) {
            val entry = element.jsonObject
            val name = entry["name"]!!.jsonPrimitive.content
            val raw = entry["invite"]!!.jsonPrimitive.content
            val expected = entry["expected"]!!.jsonObject
            val result = InviteParser.parse(raw)
            assertTrue("$name should parse: $result", result is InviteParseResult.Success)
            val invite = (result as InviteParseResult.Success).invite
            assertEquals("$name host", expected["host"]!!.jsonPrimitive.content, invite.host)
            assertEquals("$name port", expected["port"]!!.jsonPrimitive.int, invite.port)
            assertEquals("$name fp", expected["fp"]!!.jsonPrimitive.content, invite.pin)
            val formatted = InviteParser.format(invite)
            val reparsed = InviteParser.parse(formatted)
            assertTrue("$name canonical format parses", reparsed is InviteParseResult.Success)
            assertEquals("$name canonical fields", invite, (reparsed as InviteParseResult.Success).invite)
            assertTrue("$name length", utf8Size(formatted) <= Limits.MAX_INVITE_BYTES)
        }
    }

    @Test
    fun invalidInvitesRejectedWithExpectedReason() {
        val invalid = doc["invalid"] as JsonArray
        assertEquals(39, invalid.size)
        for (element in invalid) {
            val entry = element.jsonObject
            val name = entry["name"]!!.jsonPrimitive.content
            val raw = entry["invite"]!!.jsonPrimitive.content
            val reason = entry["reason"]!!.jsonPrimitive.content
            val result = InviteParser.parse(raw)
            assertTrue("$name should fail: $result", result is InviteParseResult.Failure)
            assertEquals("$name reason", reason, (result as InviteParseResult.Failure).reason.label)
        }
    }

    @Test
    fun parserRejectsLengthBeforeCharacterScan() {
        val tooLong = "strandis://" + "a".repeat(503)
        val result = InviteParser.parse(tooLong)
        assertEquals(
            InviteErrorReason.TOO_LONG,
            (result as InviteParseResult.Failure).reason,
        )
    }
}
