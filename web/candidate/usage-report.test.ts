import {describe,expect,it} from 'vitest';
import {usageReportParams,usageReportReply} from '../src/usage-report';
import {resolvedReport,reportHtml} from '../adopted/packages/web/src/dashboard/reportHtml';
const request={kind:'claude' as const,model:'',accountKey:null,insights:null};
const doc={summary:'<img src=x onerror=alert(1)>',work:[],patterns:[],recommendations:[],limitations:[]};
const wire={version:1,document:doc,text:'{"assessment":{"criteria":[{"id":"scope","score":4}]}}',kind:'claude',model:null,updated_at_ms:123,metrics:{tokens:0,tool_calls:null,sub_ratio:null,cache_ratio:null,cost_usd:null}};
describe('native generated report',()=>{
 it('uses the five existing analysis runner selections without changing report validation',()=>{
  for(const kind of ['claude','codex','muse','agy','copilot'] as const){
   expect(usageReportParams({...request,kind}).settings.kind).toBe(kind);
   expect(usageReportReply({...wire,kind},kind).kind).toBe(kind);
   expect(()=>usageReportReply({...wire,kind:'unknown'},kind)).toThrow();
  }
 });
 it('requires a server document and never reparses the raw text for an assessment',()=>{
  expect(usageReportParams(request)).toEqual({settings:{kind:'claude',model:null},account_key:null,insights:null});
  const report=usageReportReply(wire,'claude');expect(report.metrics?.tokens).toBe(0);
  expect(usageReportParams({...request,model:'a'.repeat(100)}).settings.model).toHaveLength(100);
  expect(()=>usageReportParams({...request,model:'a'.repeat(101)})).toThrow();
  expect(()=>usageReportReply({...wire,model:'a'.repeat(101)},'claude')).toThrow();
  expect(resolvedReport(report).assessment).toBeUndefined();
  expect(reportHtml(report,'scope')).toContain('&lt;img');
  expect(()=>usageReportReply({...wire,document:null},'claude')).toThrow();
  expect(()=>usageReportReply({...wire,document:{...doc,assessment:{criteria:[{id:'scope',score:4,reason:'x',improvement:'',priority:'low'}]}}},'claude')).toThrow();
  expect(()=>usageReportReply({...wire,metrics:{...wire.metrics,tokens:-1}},'claude')).toThrow();
 });
});
