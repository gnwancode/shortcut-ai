# Legacy implementation (v0.2.0)

The previous Python + Electron implementation is **no longer in the working
tree**. It is archived in the Git tag `legacy-python-electron` (commit
`4743d16`) for reference and rollback.

## Why it was removed

- Python backend: ~121 MB RSS and ~5.4 s just to import modules
- Runtime footprint: ~103 MB venv + ~292 MB `node_modules`
- Local HTTP server with a token file, permissive CORS and open `/docs`
- Foreground-window capture via PowerShell: 369–457 ms per hotkey

The Rust + Tauri build removes the HTTP surface, uses native Win32 calls, and
ships as a ~2.5 MB installer.

## Inspecting the archive

```bash
git show legacy-python-electron:backend/main.py
git worktree add ../shortcut-ai-legacy legacy-python-electron
```

Remove the worktree when done:

```bash
git worktree remove ../shortcut-ai-legacy
```

## Data compatibility

The Rust build reads and migrates the old files (`config.json`,
`custom_prompts.json`, `history.db`, Credential Manager entries). Running the
legacy build afterwards is not supported; it would see an older schema.

Legacy artifacts were never part of the installer or runtime bundle.
