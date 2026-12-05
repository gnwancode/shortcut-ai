"""
Pytest configuration — keeps tests fully hermetic.

- Points RIGHTCLICK_AI_DATA at a fresh temp dir BEFORE any app module is
  imported, so config.json / history.db / keys.json never touch the real
  ~/.rightclick-ai.
- Forces the Fernet (file-based) fallback for API keys instead of the real OS
  credential store / keyring, so the user's Windows Credential Manager is never
  mutated by tests.
"""

import os
import sys
import tempfile
from pathlib import Path

BACKEND_DIR = Path(__file__).resolve().parent.parent
if str(BACKEND_DIR) not in sys.path:
    sys.path.insert(0, str(BACKEND_DIR))

_TMP_DATA = Path(tempfile.mkdtemp(prefix="rightclick-ai-test-"))
os.environ["RIGHTCLICK_AI_DATA"] = str(_TMP_DATA)

# Force pure-Fernet file storage — never touch the real keyring.
from utils import security  # noqa: E402
security._keyring_available = False
