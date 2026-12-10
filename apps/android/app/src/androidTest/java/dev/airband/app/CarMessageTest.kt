package dev.airband.app

import android.app.Notification
import android.app.NotificationManager
import android.content.Intent
import android.os.Bundle
import android.os.SystemClock
import androidx.core.app.NotificationCompat
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.airband_radio.*

@RunWith(AndroidJUnit4::class)
class CarMessageTest {
    @Test fun demoChatSurvivesBackgroundAndKeepsNewChatWords() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val context = instrumentation.targetContext
        org.junit.Assume.assumeTrue("Use the isolated -PsecondCopy build", context.packageName.endsWith(".second"))
        Onboarded.set(context)
        val activity = instrumentation.startActivitySync(Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        try {
            instrumentation.runOnMainSync {
                val radio = Radio.get()
                radio.tryDemo()
                assertEquals("New chat", Words.feed.newAgent)
                assertEquals("New chat in demo shop", newAgentIn("demo shop"))
                radio.setCalling(true)
                radio.setFront(false)
                assertTrue(radio.view!!.calling)
                radio.setCalling(false)
                assertFalse(radio.view!!.calling)
            }
        } finally {
            instrumentation.runOnMainSync { activity.finish() }
        }
    }

    @Test fun openNewChatFromTeam() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val context = instrumentation.targetContext
        org.junit.Assume.assumeTrue("Use the isolated -PsecondCopy build", context.packageName.endsWith(".second"))
        Onboarded.set(context)
        val activity = instrumentation.startActivitySync(Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        try {
            instrumentation.runOnMainSync { Radio.get().tryDemo() }
            var team = ""
            var before = emptySet<String>()
            fun visibleNodes(): List<android.view.accessibility.AccessibilityNodeInfo> {
                val found = mutableListOf<android.view.accessibility.AccessibilityNodeInfo>()
                fun visit(node: android.view.accessibility.AccessibilityNodeInfo) {
                    found.add(node)
                    for (index in 0 until node.childCount) node.getChild(index)?.let { visit(it) }
                }
                instrumentation.uiAutomation.rootInActiveWindow?.let { visit(it) }
                return found
            }
            fun waitFor(block: () -> Boolean) {
                val until = SystemClock.elapsedRealtime() + 15000
                while (SystemClock.elapsedRealtime() < until) {
                    if (block()) return
                    SystemClock.sleep(150)
                }
                fail("Timed out in $team: " + visibleNodes().mapNotNull { it.text ?: it.contentDescription }.joinToString().take(900))
            }
            waitFor {
                instrumentation.runOnMainSync {
                    val radio = Radio.get()
                    radio.refresh()
                    radio.view?.rooms?.firstOrNull()?.let { room ->
                        team = room.name
                        before = room.members.map { it.id }.toSet()
                        radio.look(room.id)
                    }
                }
                team.isNotEmpty()
            }
            waitFor {
                val nodes = visibleNodes().filter { it.contentDescription?.toString() == "New chat in $team" }
                nodes.any { node ->
                    var button: android.view.accessibility.AccessibilityNodeInfo? = node
                    while (button != null && !button.isClickable) button = button.parent
                    button?.performAction(android.view.accessibility.AccessibilityNodeInfo.ACTION_CLICK) == true
                } == true
            }
            waitFor {
                val labels = visibleNodes().map { it.text?.toString() }
                "New chat" in labels && "Start" in labels
            }
            waitFor {
                val start = visibleNodes().firstOrNull { it.text?.toString() == "Start" }
                var button = start
                while (button != null && !button.isClickable) button = button.parent
                button?.isEnabled == true && button.performAction(android.view.accessibility.AccessibilityNodeInfo.ACTION_CLICK)
            }
            waitFor {
                var opened = false
                instrumentation.runOnMainSync {
                    val radio = Radio.get()
                    val selected = radio.view?.focus?.agent
                    opened = radio.newAgentAsk == null && selected != null && selected !in before
                }
                opened
            }
        } finally {
            instrumentation.runOnMainSync { activity.finish() }
        }
    }

    @Test fun readAndReplyTargetOnlyTheChosenMessage() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val manager = context.getSystemService(NotificationManager::class.java)
        val note = OpenedNotice("test-station", "one", "Test agent", "", "First report", "T", null,
            "test-team", "agent", false, emptyList(), false, NoticeButtonSet.REPLY, "thread",
            NoticeLevel.ACTIVE, null, "test-one", 1uL, false, null, null)
        val second = note.copy(message = "two", tag = "test-two", body = "Second report")
        fun active(tag: String) = manager.activeNotifications.firstOrNull { it.tag == tag }?.notification
        fun await(condition: () -> Boolean) {
            val deadline = SystemClock.elapsedRealtime() + 8000
            while (!condition() && SystemClock.elapsedRealtime() < deadline) SystemClock.sleep(100)
            assertTrue(condition())
        }
        try {
            Notices.show(context, note)
            Notices.show(context, second)
            await { active(note.tag) != null && active(second.tag) != null }
            val first = active(note.tag)!!
            assertEquals("First report", NotificationCompat.MessagingStyle.extractMessagingStyleFromNotification(first)!!.messages.single().text.toString())
            first.actions.single { it.semanticAction == Notification.Action.SEMANTIC_ACTION_MARK_AS_READ }.actionIntent.send()
            await { active(note.tag) == null }
            val reply = active(second.tag)!!.actions.single { it.semanticAction == Notification.Action.SEMANTIC_ACTION_REPLY }
            val input = reply.remoteInputs.single()
            val data = Intent()
            android.app.RemoteInput.addResultsToIntent(arrayOf(input), data, Bundle().apply { putCharSequence(input.resultKey, "Test reply") })
            reply.actionIntent.send(context, 0, data)
            // The synthetic computer is not paired. Its failure appears on this message, without sending to another.
            await { active(second.tag)?.extras?.getCharSequence(Notification.EXTRA_TITLE)?.startsWith("Not delivered") == true }
            Notices.show(context, note.copy(permission = true))
            await { active(note.tag) != null }
            assertTrue(active(note.tag)!!.actions.isNullOrEmpty())
        } finally {
            manager.cancel(note.tag, 0)
            manager.cancel(second.tag, 0)
        }
    }
}
