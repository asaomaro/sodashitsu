from pathlib import Path
import os,subprocess,sys
base=Path(__file__).resolve().parent
owned=base/'formal-v1-environment';owned.mkdir(mode=0o700)
for name in ('home','tmp','config','data','cache','state'):(owned/name).mkdir(mode=0o700)
env={'PATH':'/usr/bin:/bin','HOME':str(owned/'home'),'TMPDIR':str(owned/'tmp'),'XDG_CONFIG_HOME':str(owned/'config'),'XDG_DATA_HOME':str(owned/'data'),'XDG_CACHE_HOME':str(owned/'cache'),'XDG_STATE_HOME':str(owned/'state'),'LANG':'C.UTF-8','CARGO_HOME':'/home/asaomaro/.cargo','RUSTUP_HOME':'/home/asaomaro/.rustup'}
cargo='/home/asaomaro/.cargo/bin/cargo'
result=subprocess.run(['/usr/bin/python3',str(base/'formal.py')],env=env,timeout=65)
sys.exit(result.returncode)
