import { describe, expect, it } from 'vitest';
import { packageCandidates, packageReceipt } from '../src/extension-packages';
const id='12345678-1234-4234-8234-123456789abc', digest='a'.repeat(64);
const target={scope:'project',workspace_id:id};
const candidate={key:id,digest,path:'/project/plugins/a.sodaplugin',target,root:'/project',id:'sample',version:'1.0.0',name:'Sample',description:'',allow:[],files:2};
const receipt={operation_id:id,write_id:id,key:id,digest,change:{kind:'package_install',target},status:'succeeded',changed:true,error:null,effect:'replaced',cleanup_incomplete:false,artifact:{install_id:id,state:'complete'},result:{id:'sample',version:'1.0.0',digest,install_id:id,enabled:false,updated:false}};
describe('package native responses',()=>{
  it('checks bounded candidate identity and target',()=>{
    expect(packageCandidates({candidates:[candidate],limited:false}).candidates[0]).toEqual(candidate);
    for(const value of [{...candidate,key:'x'},{...candidate,digest:'x'},{...candidate,root:null},{...candidate,target:{...target,extra:true}}])
      expect(()=>packageCandidates({candidates:[value],limited:false})).toThrow();
  });
  it('accepts the actual scalar limits and rejects controls and file counts',()=>{
    const max={...candidate,name:'😀'.repeat(80),description:'😀'.repeat(200),files:128};
    expect(packageCandidates({candidates:[max],limited:false}).candidates[0]).toEqual(max);
    for(const bad of [{...max,name:'😀'.repeat(81)},{...max,description:'x'.repeat(201)},{...max,name:'a\u0085b'},{...max,files:0},{...max,files:129},{...max,description:null},{...max,id:'../bad'},{...max,version:'1.0'},{...max,version:'4294967296.0.0'}])
      expect(()=>packageCandidates({candidates:[bad],limited:false})).toThrow();
  });
  it('retains actual artifact and rejects fabricated success',()=>{
    expect(packageReceipt(receipt).artifact?.state).toBe('complete');
    expect(()=>packageReceipt({...receipt,result:null})).toThrow();
    expect(()=>packageReceipt({...receipt,change:{kind:'package_enable',target}})).toThrow();
    expect(()=>packageReceipt({...receipt,result:{...receipt.result,enabled:true}})).toThrow();
    expect(()=>packageReceipt({...receipt,result:{...receipt.result,digest:'b'.repeat(64)}})).toThrow();
    expect(()=>packageReceipt({...receipt,artifact:{...receipt.artifact,install_id:'99999999-1234-4234-8234-123456789abc'}})).toThrow();
    expect(()=>packageReceipt({...receipt,status:'running',result:null,changed:null,effect:'none'})).toThrow();
    const enable={...receipt,key:'project:sample',change:{kind:'package_enable',target},artifact:null,result:{id:'sample',install_id:id,action:'enable',enabled:true,changed:true}};
    expect(packageReceipt(enable).result).toEqual(enable.result);
    expect(()=>packageReceipt({...enable,result:{...enable.result,changed:false}})).toThrow();
  });
});
