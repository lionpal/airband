package dev.airband.app

import java.io.File
import java.nio.file.Files
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

class AttachCacheTest {
    private lateinit var tempRoot: File
    private lateinit var attachRoot: File
    private lateinit var cache: AttachCache

    @Before
    fun setUp() {
        tempRoot = Files.createTempDirectory("airband-attach-cache-test").toFile()
        attachRoot = File(tempRoot, "attach").apply { mkdirs() }
        cache = AttachCache(attachRoot)
    }

    @After
    fun tearDown() {
        tempRoot.deleteRecursively()
    }

    private fun deleteAll(files: List<File>) {
        files.forEach { it.deleteRecursively() }
    }

    private fun emptySnapshot(
        trayIds: Set<String> = emptySet(),
        trayStills: Set<String> = emptySet(),
        uploadIds: Set<String> = emptySet(),
        uploadStills: Set<String> = emptySet(),
        heldIds: Set<String> = emptySet(),
        sendingStills: Set<String> = emptySet(),
        visibleMessages: List<AttachCache.VisibleMessage> = emptyList(),
        allAgentsView: Boolean = false,
    ) = AttachCache.CleanupSnapshot(
        trayIds = trayIds,
        trayStills = trayStills,
        uploadIds = uploadIds,
        uploadStills = uploadStills,
        heldIds = heldIds,
        sendingStills = sendingStills,
        visibleMessages = visibleMessages,
        allAgentsView = allAgentsView,
    )

    @Test
    fun plainFileFolderIsDeletedWhenUploadFinishes() {
        val dir = File(attachRoot, "item-pdf").apply { mkdirs() }
        val pdf = File(dir, "spec.pdf").apply { writeText("pdf-bytes") }

        deleteAll(cache.releaseUploaded("item-pdf", "u1", null))

        assertFalse(pdf.exists())
        assertFalse(dir.exists())
        assertFalse(cache.hasKeptStills())
    }

    @Test
    fun photoStillSurvivesQueuedAndTakeBackAndIsDeletedOnceDelivered() {
        val dir = File(attachRoot, "item-photo").apply { mkdirs() }
        val upload = File(dir, "abc-photo-1.jpg").apply { writeText("upload-jpeg") }
        val still = File(dir, "abc-photo-1.jpg.still.jpg").apply { writeText("still-jpeg") }

        // 1. Upload finishes and leaves `view.held`: upload copy is removed, still stays on disk.
        deleteAll(cache.releaseUploaded("item-photo", "u1", still.path))
        assertFalse("upload copy should be removed", upload.exists())
        assertTrue("still must stay while message is queued", still.exists())
        assertTrue(cache.hasKeptStills())

        // 2. Queued message in the chat keeps the still alive.
        deleteAll(
            cache.sweep(
                emptySnapshot(
                    visibleMessages = listOf(
                        AttachCache.VisibleMessage(listOf(still.path), queued = true, sending = false),
                    ),
                ),
            ),
        )
        assertTrue("still must stay while queued", still.exists())
        assertTrue(cache.hasKeptStills())

        // 3. Switching to another agent's chat while still queued does not delete the still.
        deleteAll(cache.sweep(emptySnapshot(allAgentsView = false)))
        assertTrue("still must stay when viewing another chat", still.exists())

        // 4. Take back restores the upload to the tray: still stays and folder key is recovered.
        assertEquals("item-photo", cache.keyFromStill(still.path))
        deleteAll(
            cache.sweep(
                emptySnapshot(
                    trayIds = setOf("u1"),
                    trayStills = setOf(still.path),
                    uploadIds = setOf("u1"),
                    uploadStills = setOf(still.path),
                ),
            ),
        )
        assertTrue("still must stay after Take back", still.exists())
        assertFalse("tray owns the still again", cache.hasKeptStills())

        // 5. Resend -> queued -> delivered: still stays while queued, then folder is deleted once delivered.
        deleteAll(cache.releaseUploaded("item-photo", "u1", still.path))
        assertTrue(still.exists())
        deleteAll(
            cache.sweep(
                emptySnapshot(
                    visibleMessages = listOf(
                        AttachCache.VisibleMessage(listOf(still.path), queued = true, sending = false),
                    ),
                ),
            ),
        )
        assertTrue(still.exists())

        deleteAll(
            cache.sweep(
                emptySnapshot(
                    visibleMessages = listOf(
                        AttachCache.VisibleMessage(listOf(still.path), queued = false, sending = false),
                    ),
                ),
            ),
        )
        assertFalse("still must be deleted once message is delivered", still.exists())
        assertFalse("item folder must be deleted so cacheDir/attach does not grow", dir.exists())
        assertFalse(cache.hasKeptStills())
    }

    @Test
    fun videoSourceAndEncodedCopyDeletedImmediatelyWhileStillStays() {
        val dir = File(attachRoot, "item-video").apply { mkdirs() }
        val source = File(dir, "source.mp4").apply { writeText("big-source") }
        val encoded = File(dir, "xyz-video-1.mp4").apply { writeText("encoded-mp4") }
        val still = File(dir, "xyz-video-1.mp4.still.jpg").apply { writeText("first-frame") }

        // Even if Send ran before TrayItem.still was populated, fallback finds the `.still.jpg` in the folder.
        deleteAll(cache.releaseUploaded("item-video", "u-vid", null))

        assertFalse(source.exists())
        assertFalse(encoded.exists())
        assertTrue(still.exists())
        assertTrue(cache.hasKeptStills())
    }

    @Test
    fun discardingOutgoingMessageDeletesItsStillImmediately() {
        val dir = File(attachRoot, "item-discard").apply { mkdirs() }
        val still = File(dir, "p.jpg.still.jpg").apply { writeText("still") }

        deleteAll(cache.releaseUploaded("item-discard", "u-disc", still.path))
        assertTrue(still.exists())

        deleteAll(cache.discardStills(listOf(still.path)))
        assertFalse(still.exists())
        assertFalse(dir.exists())
        assertFalse(cache.hasKeptStills())
    }

    @Test
    fun externalStillOutsideAttachRootIsNeverKeyedOrDeleted() {
        val outside = File(tempRoot, "core-pictures").apply { mkdirs() }
        val externalStill = File(outside, "pic-1.jpg").apply { writeText("core-cached") }
        val dir = File(attachRoot, "item-ext").apply { mkdirs() }

        assertNull(cache.keyFromStill(externalStill.path))
        deleteAll(cache.releaseUploaded("item-ext", "u-ext", externalStill.path))

        assertTrue("file outside attachRoot must never be deleted", externalStill.exists())
        assertFalse(dir.exists())
    }

    @Test
    fun startupCleanupRemovesLeftoverFoldersFromPriorLaunches() {
        val oldDir = File(attachRoot, "old-session-item").apply { mkdirs() }
        File(oldDir, "stale.still.jpg").writeText("stale")

        val stale = cache.staleOnStartup()
        // New attachment created after startup snapshot is not part of `stale`.
        val newDir = File(attachRoot, "new-session-item").apply { mkdirs() }
        val fresh = File(newDir, "fresh.still.jpg").apply { writeText("fresh") }

        deleteAll(stale)

        assertFalse(oldDir.exists())
        assertTrue(fresh.exists())
    }
}
