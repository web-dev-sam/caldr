package com.webry.caldr

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Environment
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import androidx.activity.result.ActivityResult
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import java.util.concurrent.Executors

// Written by hand (the backup folder, registered from src-tauri/src/backup/android.rs): restore it if
// `tauri android init` regenerates this folder.

private const val FLAGS =
  Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION
private const val EXTERNAL_STORAGE = "com.android.externalstorage.documents"
// The phone's own storage, as the external storage provider names its documents.
private const val PRIMARY = "primary:"
// What the backup files are to the storage: bytes, which keeps their names as caldr gives them.
private const val BYTES = "application/octet-stream"

@InvokeArg
class ChooseArgs {
  var previous: String? = null
  lateinit var suggested: String
}

@InvokeArg
class TreeArgs {
  lateinit var tree: String
}

@InvokeArg
class CreateArgs {
  lateinit var tree: String
  lateinit var name: String
}

@InvokeArg
class DocumentArgs {
  lateinit var id: String
}

@InvokeArg
class OpenArgs {
  lateinit var id: String
  lateinit var mode: String
}

@InvokeArg
class RenameArgs {
  lateinit var id: String
  lateinit var name: String
}

/**
 * The backup folder a phone picks once with the system's folder picker. Android keeps the grant across
 * restarts (not across a reinstall); the folder's files are documents of the storage framework, which
 * stay when caldr is uninstalled. Rust names and rotates the files; this lists, creates, opens, renames
 * and removes them, off the UI thread (Tauri calls a plugin on the activity's), and answers every call.
 */
@TauriPlugin
class BackupFolderPlugin(private val activity: Activity) : Plugin(activity) {
  private val resolver
    get() = activity.contentResolver

  // One at a time, in order: a write's create, open and rename never overtake each other.
  private val worker = Executors.newSingleThreadExecutor()

  // The suggested folder made for the picker, until it answers: removed again (when still empty)
  // unless the person chose it.
  @Volatile private var madeForPicker: File? = null

  private fun work(invoke: Invoke, body: () -> Unit) =
    worker.execute {
      try {
        body()
      } catch (error: Exception) {
        invoke.reject(error.message ?: error.toString())
      }
    }

  /** The folder picker; answers `uri`, the folder granted for good, or nothing when cancelled. */
  @Command
  fun chooseFolder(invoke: Invoke) {
    val args = invoke.parseArgs(ChooseArgs::class.java)
    work(invoke) {
      val initial = initialFolder(args)
      activity.runOnUiThread {
        try {
          val intent = Intent(Intent.ACTION_OPEN_DOCUMENT_TREE)
          intent.addFlags(FLAGS or Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION)
          intent.putExtra(DocumentsContract.EXTRA_INITIAL_URI, initial)
          startActivityForResult(invoke, intent, "folderChosen")
        } catch (error: Exception) {
          invoke.reject(error.message ?: error.toString())
        }
      }
    }
  }

  @ActivityCallback
  private fun folderChosen(invoke: Invoke, result: ActivityResult) {
    val tree = result.data?.data?.takeIf { result.resultCode == Activity.RESULT_OK }
    val made = madeForPicker
    madeForPicker = null
    work(invoke) {
      val answer = JSObject()
      if (tree != null) {
        resolver.takePersistableUriPermission(tree, FLAGS)
        answer.put("uri", tree.toString())
      }
      val chosenMade =
        tree != null && made != null && DocumentsContract.getTreeDocumentId(tree) == documentId(made)
      if (made != null && !chosenMade) made.delete()
      invoke.resolve(answer)
    }
  }

  /** Gives back the grant of a folder no longer used, once the new one is kept. */
  @Command
  fun release(invoke: Invoke) {
    val tree = Uri.parse(invoke.parseArgs(TreeArgs::class.java).tree)
    work(invoke) {
      resolver.releasePersistableUriPermission(tree, FLAGS)
      invoke.resolve()
    }
  }

  /**
   * Where the picker opens: the folder chosen before while it is still there, else
   * `Documents/<suggested>`, made for the picker when missing (removed again unless chosen), else
   * Documents itself.
   */
  private fun initialFolder(args: ChooseArgs): Uri {
    args.previous?.let(Uri::parse)?.takeIf { shownName(it) != null }?.let { tree ->
      return DocumentsContract.buildDocumentUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree))
    }
    val documents = Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOCUMENTS)
    val suggested = File(documents, args.suggested)
    if (!suggested.isDirectory && runCatching { suggested.mkdirs() }.getOrDefault(false)) {
      madeForPicker = suggested
    }
    val folder = if (suggested.isDirectory) suggested else documents
    return DocumentsContract.buildDocumentUri(EXTERNAL_STORAGE, documentId(folder))
  }

  /** `primary:Documents/caldr` for a folder of the phone's own storage. */
  private fun documentId(folder: File): String =
    PRIMARY + folder.absolutePath.removePrefix(Environment.getExternalStorageDirectory().absolutePath + "/")

  /** `name`, the folder as the phone shows it, while caldr holds its grant and it is a folder. */
  @Command
  fun folder(invoke: Invoke) {
    val tree = Uri.parse(invoke.parseArgs(TreeArgs::class.java).tree)
    work(invoke) {
      val answer = JSObject()
      val granted =
        resolver.persistedUriPermissions.any {
          it.uri == tree && it.isReadPermission && it.isWritePermission
        }
      if (granted) {
        shownName(tree)?.let { answer.put("name", it) }
      }
      invoke.resolve(answer)
    }
  }

  /**
   * `Documents/caldr` on the phone's own storage, the folder's own name elsewhere (and for a storage's
   * root); null when it is gone.
   */
  private fun shownName(tree: Uri): String? {
    val id = DocumentsContract.getTreeDocumentId(tree)
    val root = DocumentsContract.buildDocumentUriUsingTree(tree, id)
    val columns = arrayOf(Document.COLUMN_DISPLAY_NAME, Document.COLUMN_MIME_TYPE)
    return runCatching {
        resolver.query(root, columns, null, null, null)?.use { row ->
          if (!row.moveToFirst() || row.getString(1) != Document.MIME_TYPE_DIR) {
            null
          } else if (tree.authority == EXTERNAL_STORAGE && id.startsWith(PRIMARY)) {
            id.removePrefix(PRIMARY).ifEmpty { row.getString(0) }
          } else {
            row.getString(0)
          }
        }
      }
      .getOrNull()
  }

  /** `files`: each file's `name`, `id` (its document's URI) and `written` (ms since 1970). */
  @Command
  fun list(invoke: Invoke) {
    val tree = Uri.parse(invoke.parseArgs(TreeArgs::class.java).tree)
    work(invoke) {
      val children =
        DocumentsContract.buildChildDocumentsUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree))
      val columns =
        arrayOf(
          Document.COLUMN_DOCUMENT_ID,
          Document.COLUMN_DISPLAY_NAME,
          Document.COLUMN_LAST_MODIFIED,
          Document.COLUMN_MIME_TYPE,
        )
      val files = JSArray()
      val listed =
        resolver.query(children, columns, null, null, null)?.use { row ->
          while (row.moveToNext()) {
            if (row.getString(3) == Document.MIME_TYPE_DIR) continue
            val file = JSObject()
            file.put("name", row.getString(1))
            file.put("id", DocumentsContract.buildDocumentUriUsingTree(tree, row.getString(0)).toString())
            file.put("written", if (row.isNull(2)) 0L else row.getLong(2))
            files.put(file)
          }
        }
      if (listed == null) {
        invoke.reject("The backup folder can't be read")
      } else {
        val answer = JSObject()
        answer.put("files", files)
        invoke.resolve(answer)
      }
    }
  }

  /** A new empty file `name` in the folder; answers its `id`. */
  @Command
  fun create(invoke: Invoke) {
    val args = invoke.parseArgs(CreateArgs::class.java)
    work(invoke) {
      val tree = Uri.parse(args.tree)
      val folder = DocumentsContract.buildDocumentUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree))
      val created = DocumentsContract.createDocument(resolver, folder, BYTES, args.name)
      if (created == null) {
        invoke.reject("Couldn't make ${args.name} in the backup folder")
      } else {
        answer(invoke, created)
      }
    }
  }

  /** The file `id` opened in `mode` (`r`, `wt`); answers `fd`, which the caller then owns. */
  @Command
  fun open(invoke: Invoke) {
    val args = invoke.parseArgs(OpenArgs::class.java)
    work(invoke) {
      val descriptor = resolver.openFileDescriptor(Uri.parse(args.id), args.mode)
      if (descriptor == null) {
        invoke.reject("Couldn't open a file in the backup folder")
      } else {
        val answer = JSObject()
        answer.put("fd", descriptor.detachFd())
        invoke.resolve(answer)
      }
    }
  }

  /**
   * The file `id` renamed to `name`; answers its `id` and `name` now: a provider may give another
   * name than asked (`… (1).age` beside a file named alike), which the caller then refuses.
   */
  @Command
  fun rename(invoke: Invoke) {
    val args = invoke.parseArgs(RenameArgs::class.java)
    work(invoke) {
      val renamed = DocumentsContract.renameDocument(resolver, Uri.parse(args.id), args.name)
      val name =
        renamed?.let { document ->
          resolver.query(document, arrayOf(Document.COLUMN_DISPLAY_NAME), null, null, null)?.use { row ->
            if (row.moveToFirst()) row.getString(0) else null
          }
        }
      if (renamed == null) {
        invoke.reject("Couldn't rename a file in the backup folder")
      } else {
        // A name that can't be read counts as another one: the caller removes the file.
        val answer = JSObject()
        answer.put("id", renamed.toString())
        answer.put("name", name ?: "")
        invoke.resolve(answer)
      }
    }
  }

  @Command
  fun remove(invoke: Invoke) {
    val id = invoke.parseArgs(DocumentArgs::class.java).id
    work(invoke) {
      if (DocumentsContract.deleteDocument(resolver, Uri.parse(id))) {
        invoke.resolve()
      } else {
        invoke.reject("Couldn't remove a file from the backup folder")
      }
    }
  }

  private fun answer(invoke: Invoke, document: Uri) {
    val answer = JSObject()
    answer.put("id", document.toString())
    invoke.resolve(answer)
  }
}
