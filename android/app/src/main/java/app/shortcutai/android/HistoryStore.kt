package app.shortcutai.android

import android.content.ContentValues
import android.content.Context
import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteOpenHelper

data class HistoryEntry(
    val id: Long,
    val createdAt: Long,
    val action: String,
    val input: String,
    val output: String,
    val favorite: Boolean
)

class HistoryStore(context: Context) :
    SQLiteOpenHelper(context.applicationContext, "shortcut-ai.db", null, 2) {

    override fun onCreate(db: SQLiteDatabase) {
        db.execSQL(
            """
            CREATE TABLE history (
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              created_at INTEGER NOT NULL,
              action TEXT NOT NULL,
              input TEXT NOT NULL,
              output TEXT NOT NULL,
              favorite INTEGER NOT NULL DEFAULT 0
            )
            """.trimIndent()
        )
        db.execSQL("CREATE INDEX history_created ON history(created_at DESC)")
    }

    override fun onUpgrade(db: SQLiteDatabase, oldVersion: Int, newVersion: Int) {
        if (oldVersion < 2) {
            db.execSQL("ALTER TABLE history ADD COLUMN favorite INTEGER NOT NULL DEFAULT 0")
            db.execSQL("CREATE INDEX IF NOT EXISTS history_created ON history(created_at DESC)")
        }
    }

    fun add(action: String, input: String, output: String) {
        val values = ContentValues().apply {
            put("created_at", System.currentTimeMillis())
            put("action", action)
            put("input", input.take(20_000))
            put("output", output.take(40_000))
            put("favorite", 0)
        }
        writableDatabase.insert("history", null, values)
    }

    fun recent(limit: Int = 30): List<HistoryEntry> = query(null, limit)

    fun search(text: String, limit: Int = 30): List<HistoryEntry> {
        val query = text.trim()
        if (query.isEmpty()) return recent(limit)
        val escaped = query.replace("%", "\\%").replace("_", "\\_")
        return query(
            "action LIKE ? ESCAPE '\\' OR input LIKE ? ESCAPE '\\' OR output LIKE ? ESCAPE '\\'",
            limit,
            arrayOf("%$escaped%", "%$escaped%", "%$escaped%")
        )
    }

    fun setFavorite(id: Long, favorite: Boolean) {
        val values = ContentValues().apply { put("favorite", if (favorite) 1 else 0) }
        writableDatabase.update("history", values, "id = ?", arrayOf(id.toString()))
    }

    fun delete(id: Long) {
        writableDatabase.delete("history", "id = ?", arrayOf(id.toString()))
    }

    fun exportMarkdown(entries: List<HistoryEntry>): String = buildString {
        appendLine("# Shortcut AI - Android History")
        appendLine()
        entries.forEach { entry ->
            appendLine("## ${entry.action} · ${entry.createdAt}")
            appendLine()
            appendLine(entry.output)
            appendLine()
        }
    }

    fun clear() {
        writableDatabase.delete("history", null, null)
    }

    private fun query(where: String?, limit: Int, args: Array<String>? = null): List<HistoryEntry> {
        val items = mutableListOf<HistoryEntry>()
        readableDatabase.query(
            "history",
            arrayOf("id", "created_at", "action", "input", "output", "favorite"),
            where,
            args,
            null,
            null,
            "created_at DESC",
            limit.toString()
        ).use { cursor ->
            while (cursor.moveToNext()) {
                items += HistoryEntry(
                    id = cursor.getLong(0),
                    createdAt = cursor.getLong(1),
                    action = cursor.getString(2),
                    input = cursor.getString(3),
                    output = cursor.getString(4),
                    favorite = cursor.getInt(5) != 0
                )
            }
        }
        return items
    }
}
