import {describe,it,expect} from 'vitest';
import {resourceMonitor,systemResources} from '../src/resource-monitor';
import {systemFooterSegments} from '../adopted/packages/protocol/src/systemFooter';
const system={version:1,sampled_at_ms:100,cpu_percent:null,cpu_count:null,physical_cpu_count:null,memory_total_bytes:null,memory_available_bytes:null,server_rss_bytes:null,uptime_seconds:null,load_average:null,hostname:null,is_wsl:false};
const process={id:'1:2',start_identity:'2',pid:1,parent_pid:0,name:'soda',group:'server',label:'soda',source:'server',platform:'linux',pane_id:null,cpu_percent:250,rss_bytes:0,threads:1};
const snapshot={version:1,sampled_at_ms:101,system,processes:[process],partial:true,warnings:['limited'],apps_reported:false};
describe('native resource snapshots',()=>{
 it('preserves missing host values and real process CPU above one core',()=>{const v=resourceMonitor(snapshot);expect(v.system.cpuCount).toBeNull();expect(v.system.memoryTotalBytes).toBeNull();expect(v.processes[0]).toMatchObject({cpuPercent:250,rssBytes:0});expect(v).toMatchObject({partial:true,appsReported:false});expect(systemFooterSegments(v.system,['cpu','memory','serverMemory','uptime','host'])).toEqual([]);});
 it('accepts an 80-emoji label at the UTF-8 byte limit',()=>{
  const label='😀'.repeat(80);expect(resourceMonitor({...snapshot,processes:[{...process,label}]}).processes[0]?.label).toBe(label);
  expect(()=>resourceMonitor({...snapshot,processes:[{...process,label:label+'a'}]})).toThrow();
 });
 it('enforces current identifier, warning, timestamp and thread limits',()=>{
  for(const value of [{...snapshot,sampled_at_ms:0},{...snapshot,system:{...system,sampled_at_ms:0}},{...snapshot,processes:[{...process,threads:0}]},{...snapshot,processes:[{...process,id:'x'.repeat(129)}]},{...snapshot,processes:[{...process,start_identity:'x'.repeat(129)}]},{...snapshot,processes:[{...process,name:'x'.repeat(129)}]},{...snapshot,warnings:['x'.repeat(257)]}])expect(()=>resourceMonitor(value)).toThrow();
 });
 it('rejects invalid host, row, extra fields and unsupported app-report success',()=>{for(const v of [{...snapshot,apps_reported:true},{...snapshot,processes:[{...process,cpu_percent:100001}]},{...snapshot,processes:[process,process]},{...snapshot,system:{...system,cpu_percent:101}},{...snapshot,extra:1}])expect(()=>resourceMonitor(v)).toThrow();expect(()=>systemResources({...system,memory_total_bytes:1,memory_available_bytes:2})).toThrow();});
});
