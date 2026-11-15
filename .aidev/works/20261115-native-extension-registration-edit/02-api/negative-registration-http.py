from pathlib import Path
import hashlib,subprocess,json
root=Path(__file__).resolve().parents[4];work=Path(__file__).resolve().parent
http=root/'crates/server/src/runtime/http.rs'; original_http=http.read_bytes()
needle=b'''    } else if registrations::large_edit(&request)
        && let Err(error) = registrations::edit_grant(request.headers(), &shared)
    {
        operation_error(error)
    } else {'''
assert original_http.count(needle)==1
parser=root/'crates/server/src/runtime/http/registrations.rs';original_parser=parser.read_bytes()
s=original_parser.decode();start=s.index('    let value = native::parse(');end=s.index('    serde_json::from_value(value)',start)
without_raw=(s[:start]+'    let value: Value = serde_json::from_slice(body).map_err(|_| Error::InvalidInput)?;\n'+s[end:]).encode()
cases=[('http-preauth',http,original_http,original_http.replace(needle,b'    } else {'),'large_body_authentication_and_live_same_session_grant_are_checked_before_collection',b'rejection must precede reading the missing body'),('http-raw-json',parser,original_parser,without_raw,'raw_current_json_and_target_shapes_are_rejected_without_saving',b'left: 200')]
records=[]
for name,path,original,negative,test,message in cases:
 command=['/home/asaomaro/.cargo/bin/cargo','test','--locked','-p','sodashitsu-server','--features','test-support','--test','extension_registrations',test,'--','--nocapture']
 try:
  path.write_bytes(negative)
  result=subprocess.run(command,cwd=root,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=90)
  (work/(name+'-negative.txt')).write_bytes(result.stdout)
  assert result.returncode!=0 and message in result.stdout,result.stdout[-4000:]
 finally:
  path.write_bytes(original)
  assert hashlib.sha256(path.read_bytes()).digest()==hashlib.sha256(original).digest()
 result=subprocess.run(command,cwd=root,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=90)
 (work/(name+'-positive.txt')).write_bytes(result.stdout)
 assert result.returncode==0,result.stdout[-4000:]
 records.append({'case':name,'path':str(path.relative_to(root)),'source_sha256':hashlib.sha256(original).hexdigest(),'exact_restored':True,'rebuilt_negative':'failed expected assertion','rebuilt_positive':'passed'})
(work/'http-negative-env.json').write_text(json.dumps(records,indent=2)+'\n')
print('two HTTP protections independently reverted: rebuilt negatives failed; exact bytes/SHA restored; rebuilt positives passed')
