"""Run the existing actual-ALSA regression in private state and namespaces."""
import os
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile

ROOT = Path('/workspaces/sodashiitsu-rust')
sys.path.insert(0, str(ROOT / 'scripts'))

if __name__ == '__main__':
    binary = str(Path(sys.argv[1]).resolve(strict=True))
    namespaces = [os.readlink(f'/proc/self/ns/{kind}') for kind in ('mnt', 'net', 'pid')]
    if len(sys.argv) == 6 and sys.argv[2] == '--isolated':
        assert all(own != parent for own, parent in zip(namespaces, sys.argv[3:], strict=True))
        script = ROOT / 'scripts/smoke_voice_alsa_playback.py'
        sys.argv = [str(script), binary]
        runpy.run_path(str(script), run_name='__main__')
    else:
        assert len(sys.argv) == 2
        with tempfile.TemporaryDirectory(prefix='soda-alsa-regression-session-') as temporary:
            env = {key: value for key, value in os.environ.items()
                   if key not in ('SODA_SESSION', 'DISPLAY', 'WAYLAND_DISPLAY', 'DBUS_SESSION_BUS_ADDRESS')}
            for key in ('HOME', 'XDG_CONFIG_HOME', 'XDG_DATA_HOME', 'XDG_STATE_HOME', 'XDG_CACHE_HOME', 'XDG_RUNTIME_DIR'):
                directory = Path(temporary) / key
                directory.mkdir(mode=0o700)
                env[key] = str(directory)
            subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation',
                'private', '--net', '--pid', '--fork', '--kill-child', '--mount-proc',
                sys.executable, '-B', str(Path(__file__).resolve()), binary, '--isolated', *namespaces],
                env=env, check=True)
