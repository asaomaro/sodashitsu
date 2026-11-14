"""Reproduce the actual pre-work Session baseline from the pinned product commit."""
from pathlib import Path
import subprocess, tempfile, os, json, shutil, sys
w=Path(__file__).resolve().parent
source=Path(sys.argv[1]).resolve()
head=subprocess.check_output(['git','-C',str(source),'rev-parse','HEAD'],text=True).strip()
expected=subprocess.check_output(['git','-C',str(source),'rev-parse','d7cd8e1'],text=True).strip()
assert head==expected, 'provide a detached worktree at d7cd8e1'
assert not subprocess.check_output(['git','-C',str(source),'status','--porcelain','--untracked-files=no'],text=True).strip()
with tempfile.TemporaryDirectory(prefix='soda-attributes-baseline-') as tmp:
    p=Path(tmp);(p/'src').mkdir();shutil.copyfile(w/'baseline-main.rs',p/'src/main.rs')
    (p/'Cargo.toml').write_text('[package]\nname="soda-attributes-original-baseline"\nversion="0.0.0"\nedition="2024"\n[workspace]\n[dependencies]\nserde_json="=1.0.154"\nvte="=0.15.0"\nsodashitsu-terminal={path='+json.dumps(str(source/'crates/terminal'))+'}\n')
    env=os.environ.copy();env['CARGO_TARGET_DIR']='/tmp/soda-terminal-attributes-baseline-target'
    with (w/'baseline.json').open('wb') as out,(w/'baseline-build.txt').open('wb') as log:
        subprocess.run(['/home/asaomaro/.cargo/bin/cargo','run','--manifest-path',str(p/'Cargo.toml'),'--',str(w/'oracle.json')],stdout=out,stderr=log,env=env,check=True)
    shutil.copyfile(p/'Cargo.lock',w/'baseline-Cargo.lock')
(w/'baseline-environment.json').write_text(json.dumps({'source_head':head,'source_tracked_clean':True,'product_crate':str(source/'crates/terminal'),'oracle':str(w/'oracle.json'),'harness':'baseline-main.rs'},indent=2)+'\n')
