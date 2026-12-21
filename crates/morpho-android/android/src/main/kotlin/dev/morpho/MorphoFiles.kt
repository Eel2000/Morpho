package dev.morpho

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.database.Cursor
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import android.provider.OpenableColumns
import android.webkit.MimeTypeMap
import java.io.FileNotFoundException

/**
 * The system's file and folder pickers for `morpho-files`, and the files
 * behind what they return (docs/polish.md §8).
 *
 * [pick] is called on the main thread and answers there. The rest is called
 * on the I/O runtime's threads, since a provider may be slow; each returns a
 * text: `ok` and one line per item, or `error`, its kind and its message. An
 * item is its URI, name, size, MIME type, whether it is a folder, and the
 * extension of its type, separated by tabs.
 */
internal object MorphoFiles {
    // The kinds of picker, as in crates/morpho-files/src/android.rs.
    private const val FILE = 0
    private const val FILES = 1
    private const val FOLDER = 2
    private const val SAVE = 3

    private const val UNKNOWN_TYPE = "application/octet-stream"

    private const val READ_WRITE = Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION

    /** A picker on screen: its kind, and the Rust call it answers. */
    private class Request(
        val kind: Int,
        val id: Long,
    )

    private val pending = HashMap<Int, Request>()
    private var nextCode = 0x4e00

    /** The files Rust is reading or writing, by key. */
    private val opened = HashMap<Int, ParcelFileDescriptor>()
    private var nextKey = 1

    /**
     * Shows a picker. Answers Rust's call [id] with one URI per line, none
     * when the user cancelled, or with code 1 and why it cannot be shown.
     */
    @JvmStatic
    fun pick(
        kind: Int,
        name: String,
        types: Array<String>,
        extensions: Array<String>,
        id: Long,
    ) {
        val activity = MorphoPlatform.activity()
        if (activity == null) {
            MorphoPlatform.textResult(id, 1, "the app has no activity")
            return
        }
        val intent =
            when (kind) {
                FOLDER -> pickFolder()
                SAVE -> saveFile(name, types)
                else -> openFiles(typesToOffer(types, extensions), kind == FILES)
            }
        val code = nextCode
        nextCode = if (nextCode >= 0x4eff) 0x4e00 else nextCode + 1
        pending[code] = Request(kind, id)
        try {
            activity.startActivityForResult(intent, code)
        } catch (e: ActivityNotFoundException) {
            pending.remove(code)
            MorphoPlatform.textResult(id, 1, "this device has no file picker: ${e.message}")
        }
    }

    private fun pickFolder(): Intent =
        Intent(Intent.ACTION_OPEN_DOCUMENT_TREE)
            .addFlags(READ_WRITE or Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION or Intent.FLAG_GRANT_PREFIX_URI_PERMISSION)

    private fun saveFile(
        name: String,
        types: Array<String>,
    ): Intent =
        Intent(Intent.ACTION_CREATE_DOCUMENT)
            .addCategory(Intent.CATEGORY_OPENABLE)
            .setType(typeToSave(name, types))
            .putExtra(Intent.EXTRA_TITLE, name)

    private fun openFiles(
        types: List<String>,
        several: Boolean,
    ): Intent =
        Intent(Intent.ACTION_OPEN_DOCUMENT)
            .addCategory(Intent.CATEGORY_OPENABLE)
            .setType(types.singleOrNull() ?: "*/*")
            .putExtra(Intent.EXTRA_MIME_TYPES, types.toTypedArray())
            .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, several)

    /** The activity's `onActivityResult`. False if not ours. */
    fun onResult(
        code: Int,
        result: Int,
        data: Intent?,
    ): Boolean {
        val request = pending.remove(code) ?: return false
        val uris = ArrayList<Uri>()
        if (result == Activity.RESULT_OK && data != null) {
            val clip = data.clipData
            if (request.kind == FILES && clip != null) {
                for (i in 0 until clip.itemCount) clip.getItemAt(i).uri?.let(uris::add)
            } else {
                data.data?.let(uris::add)
            }
        }
        // A `file:` URI could name one of the app's own private files.
        uris.retainAll { it.scheme == "content" }
        val picked =
            if (request.kind == FOLDER) {
                uris.map {
                    DocumentsContract.buildDocumentUriUsingTree(it, DocumentsContract.getTreeDocumentId(it))
                }
            } else {
                uris
            }
        MorphoPlatform.textResult(request.id, 0, picked.joinToString("\n"))
        return true
    }

    /**
     * The MIME types the picker offers. It cannot filter by extension, so an
     * extension becomes its type, along with the type of files Android does
     * not recognise; one Android has no type for lets every file through.
     * Rust checks the file again.
     */
    private fun typesToOffer(
        types: Array<String>,
        extensions: Array<String>,
    ): List<String> {
        val offered = LinkedHashSet(types.asList())
        for (extension in extensions) {
            offered += typeOf(extension) ?: return listOf("*/*")
        }
        if (extensions.isNotEmpty()) offered += UNKNOWN_TYPE
        return offered.ifEmpty { listOf("*/*") }.toList()
    }

    /** The type of a new file: its extension's, or the first one asked for. */
    private fun typeToSave(
        name: String,
        types: Array<String>,
    ): String = typeOf(extensionOf(name)) ?: types.firstOrNull { !it.endsWith("*") } ?: UNKNOWN_TYPE

    private fun extensionOf(name: String): String = name.substringAfterLast('.', "").lowercase()

    private fun typeOf(extension: String): String? = MimeTypeMap.getSingleton().getMimeTypeFromExtension(extension)

    /** What the provider says about a file or a folder. */
    @JvmStatic
    fun describe(
        context: Context,
        uri: String,
    ): String = answer { listOf(item(context, Uri.parse(uri))) }

    private fun item(
        context: Context,
        uri: Uri,
    ): String {
        val columns = arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)
        val type = context.contentResolver.getType(uri)
        val cursor =
            context.contentResolver.query(uri, columns, null, null, null)
                ?: throw FileNotFoundException(uri.toString())
        return cursor.use {
            if (!it.moveToFirst()) throw FileNotFoundException(uri.toString())
            line(uri, it.text(0) ?: uri.lastPathSegment.orEmpty(), it.size(1), type)
        }
    }

    /** The files and folders directly inside [folder]. */
    @JvmStatic
    fun list(
        context: Context,
        folder: String,
    ): String =
        answer {
            val uri = Uri.parse(folder)
            val inside = DocumentsContract.buildChildDocumentsUriUsingTree(uri, DocumentsContract.getDocumentId(uri))
            val columns =
                arrayOf(Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_SIZE, Document.COLUMN_MIME_TYPE)
            val cursor =
                context.contentResolver.query(inside, columns, null, null, null)
                    ?: throw FileNotFoundException(folder)
            val items = ArrayList<String>()
            cursor.use {
                while (it.moveToNext()) {
                    val document = DocumentsContract.buildDocumentUriUsingTree(uri, it.getString(0))
                    items += line(document, it.text(1).orEmpty(), it.size(2), it.text(3))
                }
            }
            items
        }

    /** Creates an empty file in [folder], unless [name] is taken. */
    @JvmStatic
    fun create(
        context: Context,
        folder: String,
        name: String,
    ): String {
        val siblings = list(context, folder)
        if (!siblings.startsWith("ok")) return siblings
        if (siblings.lines().drop(1).any { it.split('\t').getOrNull(1).equals(name, ignoreCase = true) }) {
            return "error\nexists\n${clean(name)}"
        }
        return answer {
            // The provider adds an extension when the type and the name disagree.
            val type = typeOf(extensionOf(name)) ?: UNKNOWN_TYPE
            val created =
                DocumentsContract.createDocument(context.contentResolver, Uri.parse(folder), type, name)
                    ?: throw FileNotFoundException(folder)
            listOf(item(context, created))
        }
    }

    @JvmStatic
    fun delete(
        context: Context,
        uri: String,
    ): String =
        answer {
            if (!DocumentsContract.deleteDocument(context.contentResolver, Uri.parse(uri))) {
                throw FileNotFoundException(uri)
            }
            emptyList()
        }

    /**
     * Opens a file (`r`, or `wt` to replace its contents) and answers with a
     * key and a file descriptor, which Rust uses until it calls [close]. It
     * stays Kotlin's: its provider learns from [close] that a write is
     * complete, which it would not from a detached one.
     */
    @JvmStatic
    fun open(
        context: Context,
        uri: String,
        mode: String,
    ): String =
        answer {
            val file =
                context.contentResolver.openFileDescriptor(Uri.parse(uri), mode)
                    ?: throw FileNotFoundException(uri)
            val key =
                synchronized(opened) {
                    val key = nextKey++
                    opened[key] = file
                    key
                }
            listOf("$key\t${file.fd}")
        }

    /** At the end of a file: whether its provider sent all of it. */
    @JvmStatic
    fun checkEnd(key: Int): String =
        answer {
            val file = synchronized(opened) { opened[key] }
            if (file != null && file.canDetectErrors()) file.checkError()
            emptyList()
        }

    @JvmStatic
    fun close(key: Int): String =
        answer {
            synchronized(opened) { opened.remove(key) }?.close()
            emptyList()
        }

    /** Keeps the app's access to [folder] after a restart. */
    @JvmStatic
    fun keep(
        context: Context,
        folder: String,
    ): String =
        answer {
            val tree = treeOf(Uri.parse(folder))
            try {
                context.contentResolver.takePersistableUriPermission(tree, READ_WRITE)
            } catch (_: SecurityException) {
                // A provider that only lets the app read.
                context.contentResolver.takePersistableUriPermission(tree, Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            emptyList()
        }

    /** The folder kept earlier, or nothing if it is gone or access was withdrawn. */
    @JvmStatic
    fun reopen(
        context: Context,
        folder: String,
    ): String {
        val uri = Uri.parse(folder)
        if (uri.scheme != "content" || !DocumentsContract.isTreeUri(uri)) return "ok"
        val tree = treeOf(uri)
        val kept = context.contentResolver.persistedUriPermissions.any { it.uri == tree && it.isReadPermission }
        if (!kept) return "ok"
        val found = answer { listOf(item(context, uri)) }
        return if (found.startsWith("error\nmissing") || found.startsWith("error\ndenied")) "ok" else found
    }

    /** The picked folder that [uri], a document in it, was reached through. */
    private fun treeOf(uri: Uri): Uri = DocumentsContract.buildTreeDocumentUri(uri.authority, DocumentsContract.getTreeDocumentId(uri))

    private fun Cursor.text(column: Int): String? = if (isNull(column)) null else getString(column)

    /** -1 when the provider does not know. */
    private fun Cursor.size(column: Int): Long = if (isNull(column)) -1 else getLong(column)

    private fun line(
        uri: Uri,
        name: String,
        size: Long,
        type: String?,
    ): String {
        val extension = type?.let { MimeTypeMap.getSingleton().getExtensionFromMimeType(it) }
        val folder = if (type == Document.MIME_TYPE_DIR) "1" else "0"
        return listOf(uri.toString(), name, size.toString(), type.orEmpty(), folder, extension.orEmpty())
            .joinToString("\t", transform = ::clean)
    }

    /**
     * No tab, line break or other control character: a provider's file name
     * must not pass for another field, or for another file.
     */
    private fun clean(text: String): String = text.map { if (it.isISOControl()) '\uFFFD' else it }.joinToString("")

    private fun answer(items: () -> List<String>): String =
        try {
            (listOf("ok") + items()).joinToString("\n")
        } catch (e: Exception) {
            val message = clean(e.message ?: e.javaClass.simpleName)
            "error\n${kindOf(e)}\n$message"
        }

    /**
     * The error Rust gives. For a file that is gone, a folder's provider
     * throws an `IllegalArgumentException` that names the missing file.
     */
    private fun kindOf(e: Exception): String {
        val missing = e is IllegalArgumentException && e.message.orEmpty().contains("FileNotFound")
        return when {
            e is SecurityException -> "denied"
            e is FileNotFoundException || missing -> "missing"
            else -> "other"
        }
    }
}
