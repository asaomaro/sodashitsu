import { describe, expect, it } from 'vitest';
import { insightParams, usageInsights } from '../src/usage-insights';

describe('five provider insights', () => {
  it('decodes five coverage rows and both added session kinds', () => {
    const params=insightParams({from:'2026-01-01',to:'2026-01-02',timezone:'UTC'});
    const group={key:'x',label:'x',input:0,output:0,cache_read:0,cache_write:0,total:0,calls:0,tools:0,errors:0,known_results:0};
    const kinds=['claude','codex','copilot','muse','agy'];
    const value={version:1,from:params.from,to:params.to,timezone:params.timezone,as_of_ms:1,partial:false,collecting:false,retained_from:'2025-01-01',unsupported_kinds:[],activity:{started:0,completed:0,aborted:0,failed:0},totals:group,previous:group,by_day:[],by_day_role:[],previous_by_day:[],by_kind:[],by_model:[],by_project:[],by_account:[],by_role:[],by_hour:[],tools:[],sessions:['muse','agy'].map(kind=>({...group,kind,parent:null,role:'main',project:'p',account:'a',first_at:1,last_at:1})),coverage:kinds.map(kind=>({kind,files:0,pending:0,missing:0,invalid:0,oversized:0,first_at:null,last_at:null,limited:false})),options:{kinds,models:[],projects:[],accounts:[]}};
    const decoded=usageInsights(value,params);
    expect(decoded.coverage.map(row=>row.kind)).toEqual(kinds);
    expect(decoded.sessions.map(row=>row.kind)).toEqual(['muse','agy']);
  });
});
