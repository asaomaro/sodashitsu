"""Root-only primary verification. Review agents must not run primary/source checks."""
from pathlib import Path
import hashlib,json,subprocess,tomllib,re,tarfile
root=Path(__file__).resolve().parents[3];w=Path(__file__).resolve().parent
sha=lambda b:hashlib.sha256(b).hexdigest()
d=json.loads((w/'research-sources.json').read_text());f=Path('/workspaces/sodashitsu-main-live-assistant-agents')
checks={p:sha((f/p).read_bytes())==h for p,h in d['frozen_sources'].items()}
assert all(checks.values()) and subprocess.check_output(['git','rev-parse','HEAD'],cwd=f,text=True).strip()==d['frozen_head'] and not subprocess.check_output(['git','status','--porcelain','--untracked-files=no'],cwd=f,text=True)
base='e4ff8d4';before=tomllib.loads(subprocess.check_output(['git','show',f'{base}:Cargo.lock'],cwd=root,text=True));after=tomllib.loads((root/'Cargo.lock').read_text());key=lambda p:(p['name'],p['version']);old={key(p):p for p in before['package']};new={key(p):p for p in after['package']}
assert set(new)-set(old)=={('socket2','0.6.5'),('sodashitsu-pty','0.1.0')}
changed=[k for k in old if old[k]!=new[k]];assert changed==[('tokio','1.54.1')];assert set(new[changed[0]]['dependencies'])-set(old[changed[0]]['dependencies'])=={'socket2'}
registry=Path('/home/asaomaro/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f');cache=Path('/home/asaomaro/.cargo/registry/cache/index.crates.io-1949cf8c6b5b557f');reg_checks={};archives={}
expected=dict(d['registry_sources']);
for package in json.loads((w/'t1-dependencies.json').read_text())['packages']:
 expected[f"{package['name']}-{package['version']}/Cargo.toml"]=package['manifest_sha256']
expected['tokio-1.54.1/src/process/unix/mod.rs']=d['additional_root_primary_d5']['sha256']
for rel,expect in expected.items():
 package,inside=rel.split('/',1);p=registry/rel;archive=cache/(package+'.crate');name,version=package.rsplit('-',1)
 archives[package]=sha(archive.read_bytes())==new[(name,version)]['checksum']
 with tarfile.open(archive) as tar:
  published=tar.extractfile(rel).read()
 reg_checks[rel]=sha(p.read_bytes())==expect==sha(published)
assert all(archives.values()) and all(reg_checks.values())
assert not subprocess.check_output(['git','diff',base,'--','crates/terminal','third_party','tools/compat/terminal'],cwd=root,text=True)
owned={str(p.relative_to(root)):sha(p.read_bytes()) for p in (root/'crates/pty/src').rglob('*.rs')}
counts=re.findall(r'test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored',(w/'workspace-tests.txt').read_text());count={'passed':sum(int(x[0]) for x in counts),'failed':sum(int(x[1]) for x in counts),'ignored':sum(int(x[2]) for x in counts),'suites':len(counts)}
assert count=={'passed':272,'failed':0,'ignored':0,'suites':51}
record={'root_verified':True,'frozen_head':d['frozen_head'],'frozen_tracked_clean':True,'frozen_source_hash_checks':checks,'registry_sources_match_cached_published_archives':reg_checks,'archive_sha256_matches_lock':archives,'checksum_method':'cached .crate archive SHA256 equals locked package checksum; selected archived bytes equal registry source. .cargo-checksum.json was absent in this Cargo extraction.','existing_locked_package_versions_checksums_unchanged':True,'only_new_registry_package':'socket2 0.6.5','only_existing_dependency_change':'Tokio adds socket2','terminal_kernel_all_existing_fixtures_unchanged_since':base,'owned_sources':owned,'development_fixture_sha256':sha((root/'fixtures/pty/child.py').read_bytes()),'workspace_tests':count,'additional_unique_default_unsupported_test':1,'unique_tests':273,'unsafe_boundary':'OwnedFd AsyncFd registration and pre_exec only; standalone smoke signal guard separately tested','runtime_shutdown_precondition':'wait for stops/observers before closing runtime'}
(w/'t4-source-audit.json').write_text(json.dumps(record,indent=2)+'\n');print(json.dumps({'primary_checks':'pass','workspace_tests':count,'unique_tests':273}))
