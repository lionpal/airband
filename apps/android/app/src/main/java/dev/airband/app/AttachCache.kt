package dev.airband.app

import java.io.File

/// Tracks attachment preview stills kept under `cacheDir/attach/<key>/` after their upload finishes.
/// Heavy upload/source files are removed as soon as the core stops holding the upload (`view.held`),
/// while the `.still.jpg` preview stays on disk while its message is still sending or queued (so the
/// queued message and a Take back tray restore both show the real photo) and is deleted once the
/// message can no longer be taken back.
class AttachCache(private val attachRoot: File) {
    data class KeptStill(
        val key: String,
        val id: String,
        val stillPath: String,
    )

    data class VisibleMessage(
        val stillPaths: List<String>,
        val queued: Boolean,
        val sending: Boolean,
    )

    data class CleanupSnapshot(
        val trayIds: Set<String>,
        val trayStills: Set<String>,
        val uploadIds: Set<String>,
        val uploadStills: Set<String>,
        val heldIds: Set<String>,
        val sendingStills: Set<String>,
        val visibleMessages: List<VisibleMessage>,
        val allAgentsView: Boolean,
    )

    private val keptStills = mutableListOf<KeptStill>()

    fun hasKeptStills(): Boolean = keptStills.isNotEmpty()

    /// Snapshot any leftover per-item folders from an earlier app launch to delete off the main thread.
    /// `state.looks` in the core is in-memory only, so nothing from a prior launch can still reference them.
    fun staleOnStartup(): List<File> = attachRoot.listFiles()?.toList().orEmpty()

    /// Recover the `attach/<key>` folder name for a still path that lives under `attachRoot`.
    /// Returns null for paths outside `attachRoot` (such as files cached in the core's picture store).
    fun keyFromStill(stillPath: String?): String? {
        if (stillPath.isNullOrEmpty()) return null
        val root = canonical(attachRoot) ?: return null
        val file = canonical(File(stillPath)) ?: return null
        val itemDir = file.parentFile ?: return null
        val parent = itemDir.parentFile ?: return null
        return if (parent == root) itemDir.name else null
    }

    /// Called once an upload leaves `view.held`. Returns files/folders to delete off the main thread:
    /// - For a plain file with no still, returns the whole `attach/<key>` folder.
    /// - For a photo or video with a still under `attach/<key>`, returns every other file in that folder
    ///   (source video, encoded upload copy, older trims) and keeps only the still until `sweep` releases it.
    fun releaseUploaded(key: String, id: String, stillPath: String?): List<File> {
        val dir = File(attachRoot, key)
        if (!dir.exists()) return emptyList()
        val keptStill = resolveStill(dir, stillPath)
        if (keptStill == null) {
            keptStills.removeAll { it.key == key }
            return listOf(dir)
        }
        val stillCanonical = canonical(keptStill)
        val removable = dir.listFiles()?.filter { child ->
            canonical(child) != stillCanonical
        }.orEmpty()
        val normalizedPath = keptStill.path
        if (keptStills.none { it.stillPath == normalizedPath }) {
            keptStills += KeptStill(key = key, id = id, stillPath = normalizedPath)
        }
        return removable
    }

    /// Delete any kept stills whose outgoing message was discarded by the user.
    fun discardStills(stillPaths: Collection<String>): List<File> {
        if (stillPaths.isEmpty() || keptStills.isEmpty()) return emptyList()
        val targets = stillPaths.toSet()
        val toDelete = mutableListOf<File>()
        val it = keptStills.iterator()
        while (it.hasNext()) {
            val k = it.next()
            if (k.stillPath in targets) {
                it.remove()
                toDelete += File(attachRoot, k.key)
            }
        }
        return toDelete
    }

    /// Re-evaluate kept stills against the latest view. Returns `attach/<key>` folders ready to delete
    /// off the main thread because their message can no longer be taken back.
    fun sweep(snapshot: CleanupSnapshot): List<File> {
        if (keptStills.isEmpty()) return emptyList()
        val toDelete = mutableListOf<File>()
        val it = keptStills.iterator()
        while (it.hasNext()) {
            val k = it.next()
            // Restored into the tray (for example after Take back): transfer ownership back without deleting.
            val backInTray = k.id in snapshot.trayIds ||
                k.stillPath in snapshot.trayStills ||
                k.id in snapshot.uploadIds ||
                k.stillPath in snapshot.uploadStills
            if (backInTray) {
                it.remove()
                continue
            }
            // Still uploading, retrying, or waiting in the outbox.
            if (k.id in snapshot.heldIds || k.stillPath in snapshot.sendingStills) {
                continue
            }
            val matching = snapshot.visibleMessages.filter { k.stillPath in it.stillPaths }
            if (matching.isNotEmpty()) {
                // Keep while queued (can still be taken back) or still sending.
                if (matching.any { it.queued || it.sending }) continue
                // Delivered and no longer queued: cannot be taken back anymore.
                it.remove()
                toDelete += File(attachRoot, k.key)
                continue
            }
            // Not in tray, uploads, held, sending, or visible messages. On the All-agents view the
            // recent feed covers every chat, so a missing message was either discarded or aged out.
            // While focused on another team/agent, keep it in case it is still queued elsewhere.
            if (snapshot.allAgentsView) {
                it.remove()
                toDelete += File(attachRoot, k.key)
            }
        }
        return toDelete
    }

    private fun resolveStill(dir: File, stillPath: String?): File? {
        val dirCanonical = canonical(dir) ?: return null
        if (!stillPath.isNullOrEmpty()) {
            val file = File(stillPath)
            val fileCanonical = canonical(file)
            if (file.isFile && fileCanonical?.parentFile == dirCanonical) return file
        }
        // Fallback when Send happened before Attach.done recorded `TrayItem.still` on the item.
        return dir.listFiles()
            ?.filter { it.isFile && it.name.endsWith(".still.jpg") }
            ?.maxByOrNull { it.lastModified() }
    }

    private fun canonical(file: File): File? = runCatching { file.canonicalFile }.getOrNull()
}
