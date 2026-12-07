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
    val output: String
)

class HistoryStore(context: Context) :
    SQLiteOpenHelper(context.applicationContext, "shortcut-ai.db", null, 1) {

    override fun onCreate(db: SQLiteDatabase) {
        db.execSQL(
            """
            CREATE TABLE history (
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              created_at INTEGER NOT NULL,
              action TEXT NOT NULL,
              input TEXT NOT NULL,
              output TEXT NOT NULL
            )
            """.trimIndent()
        )
    }

    override fun onUpgrade(db: SQLiteDatabase, oldVersion: Int, newVersion: Int) = Unit

    fun add(action: String, input: String, output: String) {
        val values = ContentValues().apply {
            put("created_at", System.currentTimeMillis())
            put("action", action)
            put("input", input.take(20_000))
            put("output", output.take(40_000))
        }
        writableDatabase.insert("history", null, values)
    }

    fun recent(limit: Int = 30): List<HistoryEntry> {
        val items = mutableListOf<HistoryEntry>()
        readableDatabase.query(
            "history",
            arrayOf("id", "created_at", "action", "input", "output"),
            null,
            null,
            null,
            null,
            "created_at DESC",
            limit.toString()
        ).use { cursor ->
            while (cursor.moveToNext()) {
                items += HistoryEntry(
                    cursor.getLong(0),
                    cursor.getLong(1),
                    cursor.getString(2),
                    cursor.getString(3),
                    cursor.getString(4)
                )
            }
        }
        return items
    }

    fun clear() {
        writableDatabase.delete("history", null, null)
    }
}
