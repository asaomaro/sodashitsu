"""Run preferences integration probes with fixed, already-built binaries.

Each probe establishes its own private X11, mount/network/PID/user namespace,
D-Bus and HOME. The voice probes require SODA_TEST_VOICE_HOME, SODA_TEST_APLAY
and SODA_TEST_XVFB; CORE is read-only and ALSA writes to a private file/null.
"""
import os
from pathlib import Path
import subprocess
import sys


def main():
    assert len(sys.argv) == 4
    soda, sodactl, desktop = (Path(value).resolve(strict=True) for value in sys.argv[1:])
    assert all(path.is_file() and os.access(path, os.X_OK) for path in (soda, sodactl, desktop))
    scripts = Path(__file__).resolve().parent
    for name, args in (
        ('smoke_desktop_preferences_portrait.py', (desktop,)),
        ('smoke_desktop_preferences_voice.py', (soda, desktop)),
        ('smoke_desktop_preferences_reminders.py', (soda, desktop)),
        ('smoke_desktop_preferences_cancel.py', (soda, desktop)),
        ('smoke_desktop_preferences_ownership.py', (soda, desktop)),
        ('smoke_desktop_preferences_real_cancel.py', (soda, desktop)),
        ('smoke_desktop_preferences_focus.py', (soda, sodactl, desktop)),
        ('smoke_desktop_preferences_races.py', (desktop,)),
    ):
        subprocess.run([sys.executable, '-B', str(scripts / name), *(str(arg) for arg in args)], check=True)


if __name__ == '__main__':
    main()
