import {readFile,writeFile} from 'node:fs/promises';
import {createRequire} from 'node:module';
import {createHash,randomBytes,scrypt as scryptCb,timingSafeEqual} from 'node:crypto';
import {promisify} from 'node:util';
import {execFileSync} from 'node:child_process';
import {join,resolve} from 'node:path';
import assert from 'node:assert/strict';
import {checkOutputBoundary} from '../output.mjs';
const [reference,destination]=process.argv.slice(2),ref=resolve(reference),out=resolve(destination);
await checkOutputBoundary(ref,out);
const git=(...args)=>execFileSync('git',['-C',ref,...args],{encoding:'utf8'}).trim();
assert.equal(git('rev-parse','HEAD'),'176b20258b2082fa92b70abebc07e08e3023caef');assert.equal(git('status','--porcelain','--untracked-files=no'),'');
const ts=createRequire(join(ref,'package.json'))('typescript'),scrypt=promisify(scryptCb),sources=[];let code='';
for(const [path,names] of [
 ['packages/server/src/persist/AuthFile.ts',['emptyAuthFileData']],
 ['packages/server/src/auth/AuthService.ts',['SESSION_COOKIE_NAME','TOKEN_BYTES','SESSION_ID_BYTES','SCRYPT_KEYLEN','SESSION_TTL_MS','TOUCH_PERSIST_INTERVAL_MS','sessionCookieName','DefaultAuthService','sha256Hex']],
]) {
 const raw=await readFile(join(ref,path),'utf8'),tree=ts.createSourceFile(path,raw,ts.ScriptTarget.Latest,true),picked=[];
 for(const n of tree.statements){const name=ts.isFunctionDeclaration(n)||ts.isClassDeclaration(n)?n.name?.text:ts.isVariableStatement(n)?n.declarationList.declarations[0].name.getText(tree):null;if(names.includes(name)){picked.push(name);code+=n.getText(tree).replace(/^export\s+/,'')+'\n';}}
 assert.deepEqual(picked.toSorted(),names.toSorted());sources.push({path,sha256:createHash('sha256').update(raw).digest('hex'),symbols:picked});
}
const js=ts.transpileModule(code,{compilerOptions:{target:ts.ScriptTarget.ES2024,module:ts.ModuleKind.ESNext}}).outputText;
const factory=new Function('scrypt','createHash','randomBytes','timingSafeEqual','Date',js+'; return {DefaultAuthService,sessionCookieName};');
const epoch=Date.parse('2026-11-15T00:00:00.000Z'),day=86400000,empty={schema:1,token:null,sessions:[]};
async function scenario(name,ops,initial=empty,sessionName) {
 let now=epoch,counter=0,data=structuredClone(initial),writes=[],revoked=[],ids=[],token;
 class FakeDate extends Date {constructor(...args){super(...(args.length?args:[now]));}static now(){return now;}}
 const deterministic=n=>Buffer.from(Array.from({length:n},()=>counter++%256));
 const {DefaultAuthService,sessionCookieName}=factory(scrypt,createHash,deterministic,timingSafeEqual,FakeDate);
 const store={async load(){return {kind:'ok',data:structuredClone(data)};},async save(value){data=structuredClone(value);writes.push(structuredClone(value));}};
 let auth=new DefaultAuthService(store,{cookieName:sessionCookieName(sessionName)});auth.onSessionRevoked(id=>revoked.push(id));
 const results=[];
 for(const op of ops) {
  let result;
  switch(op.type) {
   case 'initialize':result=await auth.initialize();break;
   case 'ensure':{result=await auth.ensureToken();if(result.token)token=result.token;break;}
   case 'login':{result=await auth.login(op.correct?token:op.value??'wrong-dummy-token');if(result.ok)ids.push(result.sessionId);break;}
   case 'issue':result=await auth.issueSession(op.version);ids.push(result);break;
   case 'verify':result=auth.verifySession(op.unknown?'unknown-dummy-session':op.value??ids[op.index??0]);break;
   case 'restart':auth=new DefaultAuthService(store,{cookieName:sessionCookieName(sessionName)});auth.onSessionRevoked(id=>revoked.push(id));result=await auth.initialize();break;
   case 'advance':now+=op.ms;result=now;break;
   case 'flush':result=await auth.persistTouchedSessions();break;
   case 'logout':result=await auth.logout(op.unknown?'unknown-dummy-session':ids[op.index??0]);break;
   case 'reset':token=await auth.resetToken();result=token;break;
   case 'cookie':result={set:auth.buildSetCookieHeader(op.value,!!op.secure),clear:auth.buildClearCookieHeader(!!op.secure),parsed:auth.parseSessionIdFromCookie(op.header)};break;
   default:throw Error(op.type);
  }
  results.push({result:result??null,data:structuredClone(data),memory:structuredClone(auth.data),writeCount:writes.length,revoked:[...revoked],version:auth.credentialVersion()});
 }
 return {name,initial,sessionName:sessionName??null,ops,results};
}
const cases=[];
cases.push(await scenario('lifecycle',[{type:'initialize'},{type:'ensure'},{type:'ensure'},{type:'login'},{type:'login',correct:true},{type:'verify'},{type:'verify',unknown:true},{type:'logout',unknown:true},{type:'logout'},{type:'verify'}]));
for(const delta of [14*day,14*day+1])cases.push(await scenario('ttl-'+delta,[{type:'ensure'},{type:'login',correct:true},{type:'advance',ms:delta},{type:'verify'}]));
cases.push(await scenario('touch-persist',[{type:'issue'},{type:'advance',ms:299999},{type:'verify'},{type:'flush'},{type:'advance',ms:1},{type:'flush'},{type:'advance',ms:300000},{type:'flush'}]));
cases.push(await scenario('reset',[{type:'ensure'},{type:'login',correct:true},{type:'login',correct:true},{type:'reset'},{type:'verify'},{type:'login',correct:true}]));
const seeded={schema:1,token:null,sessions:[{idHash:createHash('sha256').update('restored-dummy-session').digest('hex'),createdAt:'2026-11-01T00:00:00.000Z',lastSeenAt:'2026-11-01T00:00:00.000Z'},{idHash:'old',createdAt:'2026-10-01T00:00:00.000Z',lastSeenAt:'2026-10-01T00:00:00.000Z'}]};
cases.push(await scenario('initialize-prune',[{type:'initialize'},{type:'issue'}],seeded));
for(const sessionName of [undefined,'work','A.b-c_1'])for(const [value,header] of [
 ['abc123','other=1; soda_session=abc123'],['a+b','soda_session=a%2Bb'],['Japanese 日本 !()*~',' soda_session = %E6%97%A5%E6%9C%AC '],['x','soda_session=%E0%A4%A'],['x','soda_session=%'],['x','soda_session=first; soda_session=second'],['x','soda_session_work=named; soda_session=default'],['x','soda_session=%F0%9F%98%80'],['x','soda_session=a+b'],['x','soda_session=%ED%A0%80'],
 ])cases.push(await scenario('cookie-'+cases.length,[{type:'cookie',value,header,secure:false},{type:'cookie',value,header,secure:true}],empty,sessionName));
cases.push(await scenario('restart',[{type:'ensure'},{type:'login',correct:true},{type:'restart'},{type:'verify'}]));
const restoredHash=createHash('sha256').update('restored-dummy-session').digest('hex');
cases.push(await scenario('epoch-zero',[{type:'initialize'},{type:'verify',value:'restored-dummy-session'},{type:'advance',ms:300000},{type:'flush'}],{schema:1,token:null,sessions:[{idHash:restoredHash,createdAt:'1970-01-01T00:00:00.000Z',lastSeenAt:'1970-01-01T00:00:00.000Z'}]}));
cases.push(await scenario('duplicate-session-records',[{type:'initialize'},{type:'verify',value:'restored-dummy-session'},{type:'advance',ms:300000},{type:'flush'}],{schema:1,token:null,sessions:[{idHash:restoredHash,createdAt:'first',lastSeenAt:'2026-10-01T00:00:00.000Z'},{idHash:restoredHash,createdAt:'last',lastSeenAt:'2026-11-14T00:00:00.000Z'}]}));
const timestampCases=['2026-11-14T00:00:00.000Z','1970-01-01T00:00:00.000Z','1969-12-31T23:59:59.999Z','garbage','','2026-11-14','2026-11-14T00:00:00Z','2026-11-14T00:00:00.000+00:00','2026-02-30T00:00:00.000Z','Sun, 01 Nov 2026 00:00:00 GMT'].map(input=>({input,sourceParsedMs:Number.isNaN(Date.parse(input))?null:Date.parse(input),sourceEffectiveAtEpoch:Date.parse(input)||epoch,rustSupported:/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{3}Z$/.test(input)&&!Number.isNaN(Date.parse(input))&&new Date(Date.parse(input)).toISOString()===input}));
const {DefaultAuthService:CookieAuth}=factory(scrypt,createHash,randomBytes,timingSafeEqual,Date);
const cookie=new CookieAuth({});const cookieCases=[];
for(const cp of [0x9,0xa,0xb,0xc,0xd,0x20,0x85,0xa0,0x1680,0x180e,0x2000,0x2001,0x2002,0x2003,0x2004,0x2005,0x2006,0x2007,0x2008,0x2009,0x200a,0x2028,0x2029,0x202f,0x205f,0x3000,0xfeff]){
 const ch=String.fromCodePoint(cp),header=`${ch}soda_session${ch}=${ch}dummy${ch}`;
 cookieCases.push({name:'trim-'+cp.toString(16),header,parsed:cookie.parseSessionIdFromCookie(header)??null});
}
for(const header of ['soda_session=%; soda_session=later','SODA_SESSION=x','soda_session','soda_session=','soda_session=%00','soda_session=%C0%80','soda_session=%F4%90%80%80','soda_session=%EF%BB%BF','soda_session=%E2%82%AC','other=x; soda_session=a=b=c','soda_session=%2520'])cookieCases.push({name:'decode-'+cookieCases.length,header,parsed:cookie.parseSessionIdFromCookie(header)??null});
const vectors=[];
for(const [password,salt] of [['dummy-token','000102030405060708090a0b0c0d0e0f'],['日本語-dummy','ffffffffffffffffffffffffffffffff'],['',''],['x'.repeat(512),'0123456789abcdef'],['dummy-odd-hex','a12'],['dummy-prefix-hex','a1z2']]) {
 const bytes=Buffer.from(salt,'hex'),output=await scrypt(password,bytes,32),explicit=await scrypt(password,bytes,32,{N:16384,r:8,p:1});assert(output.equals(explicit));vectors.push({password,salt,hash:output.toString('hex'),logN:14,r:8,p:1,keyBytes:32});
}
const authRaw=await readFile(join(ref,'packages/server/src/persist/AuthFile.ts'),'utf8'),authTree=ts.createSourceFile('AuthFile.ts',authRaw,ts.ScriptTarget.Latest,true);
const authNode=authTree.statements.find(n=>ts.isVariableStatement(n)&&n.declarationList.declarations[0].name.getText(authTree)==='AuthFileDataSchema');assert(authNode);
const authJs=ts.transpileModule(authNode.getText(authTree),{compilerOptions:{target:ts.ScriptTarget.ES2024,module:ts.ModuleKind.ESNext}}).outputText;
const z=createRequire(join(ref,'packages/server/package.json'))('zod').z,authSchema=new Function('z',authJs+';return AuthFileDataSchema;')(z);
const schemaCases=[];
function shape(name,input){const r=authSchema.safeParse(input);schemaCases.push({name,input,accepted:r.success,...r.success?{output:r.data}:{}});}
shape('empty',empty);shape('unknown-root',{...empty,unknown:'remove'});shape('full',{schema:1,token:{salt:'',hash:'',createdAt:'',unknown:1},sessions:[{idHash:'',createdAt:'',lastSeenAt:'',unknown:2}]});
for(const field of ['schema','token','sessions']){const v=structuredClone(empty);delete v[field];shape('missing-'+field,v);for(const value of [null,42,false,'',{},[]])shape(field+'-'+JSON.stringify(value),{...empty,[field]:value});}
for(const field of ['salt','hash','createdAt']){const t={salt:'',hash:'',createdAt:''};delete t[field];shape('token-missing-'+field,{...empty,token:t});shape('token-number-'+field,{...empty,token:{salt:'',hash:'',createdAt:'',[field]:1}});}
for(const field of ['idHash','createdAt','lastSeenAt']){const t={idHash:'',createdAt:'',lastSeenAt:''};delete t[field];shape('session-missing-'+field,{...empty,sessions:[t]});shape('session-number-'+field,{...empty,sessions:[{idHash:'',createdAt:'',lastSeenAt:'',[field]:1}]});}
await writeFile(out,JSON.stringify({referenceHead:git('rev-parse','HEAD'),node:process.version,dummyCredentialsOnly:true,sources,cases,cookieCases,timestampCases,schemaCases,vectors},null,2)+'\n');
assert.equal(git('status','--porcelain','--untracked-files=no'),'');console.log(JSON.stringify({cases:cases.length,steps:cases.reduce((n,c)=>n+c.ops.length,0),vectors:vectors.length,sources:sources.length}));
