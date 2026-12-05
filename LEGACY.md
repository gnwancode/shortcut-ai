# Legacy implementation (v0.2.0)

The active application is the Rust + Tauri build in `crates/core/`, `src-tauri/`
and `src/`.

This folder tree still contains the previous implementation for reference and as
a rollback path:

| Path | What it is | Status |
|---|---|---|
| `backend/` | FastAPI server (Python 3.12), SQLite history, 5 provider SDKs | Archived |
| `electron/` | Electron 35 shell (tray, hotkey, PowerShell paste) | Archived |
| `backend/tests/` | 28 pytest cases from the old backend | Archived |

## Why it was replaced

Measured on the development machine:

- Python backend: **121.7 MB** RSS and **5.4 s** just to import modules
- Foreground-window capture via PowerShell: **369–457 ms** per hotkey
- Runtime footprint: **103 MB** venv + **292 MB** node_modules
- A local HTTP server with a token file, `allow_origins=["*"]`, and an
  unauthenticated `/docs` + `/openapi.json`

The Rust build removes the HTTP surface entirely and uses native Win32 calls for
clipboard, foreground window and paste.

## Running the old build

Only for comparison. Requires Python 3.10+, Node 18+, and the old dependency
trees:

```bat
cd backend
python -m venv venv
venv\Scripts\activate
pip install -r requirements.txt
python main.py
```

Then, in a second terminal:

```bat
cd electron
npm install
npx electron .
```

## Data compatibility

The Rust build reads and migrates the same files (`config.json`,
`custom_prompts.json`, `history.db`, Credential Manager entries). Running the old
build afterwards would downgrade the history schema experience but not the data:
the added `content` column and FTS table are ignored by the Python code.

Keep `backend/` and `electron/` out of release artifacts; they are not needed at
runtime.
