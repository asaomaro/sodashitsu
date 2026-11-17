#!/usr/bin/env python3
"""Actual Rust/Node example stdio, not provider/Authority/browser integration."""
import argparse,html,json,os,re,selectors,subprocess,tempfile,time,uuid
from html.parser import HTMLParser
from pathlib import Path
uid=lambda:str(uuid.uuid4())
class Form(HTMLParser):
    def __init__(self,source):
        super().__init__();self.fields={};self.buttons={};self.selects={};self.fieldsets=[];self.button=None;self.option=None;self.feed(source)
    def handle_starttag(self,tag,items):
        a=dict(items)
        if tag=='fieldset':self.fieldsets.append('disabled' in a)
        if tag=='input' and 'name' in a:self.fields[a['name']]=a.get('value','')
        if tag=='button':self.button={'attrs':a,'disabled':'disabled' in a or any(self.fieldsets),'text':''}
        if tag=='option':self.option={'value':a['value'],'disabled':'disabled' in a,'selected':'selected' in a};self.selects[a['value']]=self.option
        assert tag!='script' and 'autofocus' not in a,'static controls only'
    def handle_data(self,data):
        if self.button:self.button['text']+=data
    def handle_endtag(self,tag):
        if tag=='fieldset':self.fieldsets.pop()
        if tag=='button':self.buttons[self.button['text']]=self.button;self.button=None
        if tag=='option':self.option=None
    def disabled(self,label):return self.buttons[label]['disabled']
class Peer:
    def __init__(self,command,directory,case,features=True):
        self.root=Path(directory);self.case=case;self.project=str(self.root/'project-{{file}}');Path(self.project).mkdir()
        self.key='user:task-example';self.run,self.version,self.workspace,self.tab,self.pane,self.instance,self.other=[uid()for _ in range(7)]
        self.name=self.instance.replace('-','');self.project_now=self.project;self.main=False;self.binding=True;self.current=None;self.pending=bytearray();self.identities={};self.requests=[]
        env={k:os.environ[k]for k in ['PATH','LANG','LC_ALL','TZ']if k in os.environ};env.update(HOME=directory,SODA_EXTENSION_ID='task-example',SODA_EXTENSION_RUN_ID=self.run)
        self.child=subprocess.Popen(command,cwd=directory,env=env,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
        methods=['ext.features','ext.panes','app.register','app.result','display.set','display.close']+(['task.kinds','task.prepare','task.start','task.status','task.cancel']if features else[])
        self.send({'type':'ext.hello','v':1,'runId':self.run,'extension':{'id':'task-example','scope':'user'},'allow':['agent-start']if features else[],'onUnresponsive':'pass','methods':methods,'events':['ext.hello','ext.result','ext.error','ext.dropped','ext.panes','display.action','display.closed','app.call'],'display':{'features':['html'],'scriptEnabled':False,'limits':{}},'limits':{'lineBytes':4194304,'requestsPerSec':50,'inputBytesPerSec':2097152,'outQueueLines':512,'displays':16,'displayBytes':8388608}})
        r=self.read();assert r['method']=='app.register';assert[r['name']for r in r['params']['operations']]==['status'];self.reply(r,{'key':self.key,'version':self.version,'changed':True})
        r=self.read();assert r['method']=='ext.panes';self.reply(r,self.panes());self.display()
        if features:self.load_kinds()
    def send(self,v):self.child.stdin.write((json.dumps(v,ensure_ascii=False)+'\n').encode());self.child.stdin.flush()
    def read(self):
        end=time.monotonic()+13
        with selectors.DefaultSelector()as s:
            s.register(self.child.stdout,selectors.EVENT_READ)
            while b'\n'not in self.pending:
                remaining=end-time.monotonic();assert remaining>0 and s.select(remaining),'task example request deadline'
                b=os.read(self.child.stdout.fileno(),8192);assert b,'early task example EOF';self.pending.extend(b);assert len(self.pending)<=4*1024*1024
        line,_,rest=self.pending.partition(b'\n');self.pending[:]=rest;r=json.loads(line)
        assert set(r)in[{'id','method','params'},{'id','method'}]and str(uuid.UUID(r['id']))==r['id']
        assert all(v['id']!=r['id']for v in self.requests),'unique request IDs';self.requests.append(r);return r
    def reply(self,r,result):self.send({'type':'ext.result','id':r['id'],'ok':True,'result':result})
    def panes(self):
        foreign={'id':self.other,'workspaceId':self.workspace,'tabId':self.tab,'label':None,'project_dir':self.project_now,'content':{'kind':'app','binding':{'id':uid(),'extension_key':'user:foreign'}},'views':[]}
        own={'id':self.pane,'workspaceId':self.workspace,'tabId':self.tab,'label':None,'project_dir':self.project_now,'content':{'kind':'app','binding':{'id':self.instance,'extension_key':self.key}}if self.main else{'kind':'terminal','cwd':self.project_now,'shell':'/bin/sh'},'views':[]if self.main or not self.binding else[{'id':self.instance,'extension_key':self.key,'view_id':'task','target':'pane','pane_id':self.pane,'placement':'right'}]}
        return[foreign,own]
    def update(self):self.send({'type':'ext.panes','panes':self.panes()})
    def display(self):
        r=self.read();assert r['method']=='display.set',f'expected display, got {r["method"]}'
        p=r['params'];assert p['paneId']==self.pane and p['name']==self.name and p['kind']=='panel'and p['format']=='html'
        identity={'id':self.identities.get(self.name,uid()),'version':uid()};self.identities[self.name]=identity['id']
        self.current={**identity,'source':p['content'],'form':Form(p['content'])};self.reply(r,{'display':identity});return self.current
    def load_kinds(self):
        self.display();r=self.read();assert r['method']=='task.kinds'and r['params']=={'pane_id':self.pane,'instance_id':self.instance};self.reply(r,{'kinds':[{'kind':k,'available':k=='codex'}for k in ['claude','codex','muse','agy','copilot']]});self.display()
        assert not self.current['form'].disabled('指示を準備') and self.current['form'].disabled('新しい作業ペインで開始')
        assert self.current['form'].selects['']['selected'] and self.current['form'].selects['claude']['disabled']
        assert html.escape(self.project_now,quote=True)in self.current['source'],'literal project/template marker'
    def action(self,name,data=None,identity=None):
        identity=identity or self.current;data=data or{'value':identity['form'].fields['generation']}
        self.send({'type':'display.action','paneId':self.pane,'displayId':identity['id'],'version':identity['version'],'operationId':uid(),'name':self.name,'action':name,'data':data,'at':'2026-11-17T00:00:00Z'})
    def prepare(self,file='notes/"<task>&.md',hold=False):
        self.action('prepare',{'generation':self.current['form'].fields['generation'],'kind':'codex','task_file':file});self.display();assert self.current['form'].disabled('指示を準備')
        r=self.read();assert r['method']=='task.prepare'and r['params']=={'pane_id':self.pane,'instance_id':self.instance,'kind':'codex','task_file':file}
        value=self.status(uid(),file=file)
        if not hold:self.reply(r,value);self.display();assert not self.current['form'].disabled('新しい作業ペインで開始');assert html.escape(file,quote=True)in self.current['source']
        return r,value
    def status(self,task,state='ready',file='notes/"<task>&.md'):
        return{'task_id':task,'kind':'codex','task_file':file,'state':state,'pane_id':uid()if state=='started'else None,'run_id':uid()if state=='started'else None,'error':'task_cancelled'if state=='cancelled'else None,'save_effect':'replaced'if state=='started'else'none','cleanup_incomplete':False,'cancel_allowed':state in['preparing','ready','queued','creating']}
    def cached(self,valid=True):
        call=uid();self.send({'type':'app.call','call_id':call,'operation':'status','params':{},'target':{'workspace_id':self.workspace,'tab_id':self.tab,'pane_id':self.pane,'instance_id':self.instance,'run_id':self.run,'registration_version':self.version,'extension_key':self.key}})
        r=self.read();assert r['method']=='app.result'and r['params']['call_id']==call,f'expected read-only barrier, got {r["method"]}'
        assert r['params']['ok']==valid;self.reply(r,{});return r['params'].get('result')
    def op(self,action,task,value):
        self.action(action);self.display();r=self.read();assert r['method']=='task.'+action and r['params']=={'task_id':task};self.reply(r,value);self.display();return value
    def finish(self):
        self.child.stdin.close();assert self.child.wait(timeout=5)==0,'task example exit';assert not self.pending and self.child.stdout.read()==b''and self.child.stderr.read()==b''
    def close(self):
        if self.child.poll()is None:self.child.kill();self.child.wait(timeout=3)
        for stream in[self.child.stdin,self.child.stdout,self.child.stderr]:
            if not stream.closed:stream.close()
def flow(p):
    p.action('reset');p.display();assert p.current['form'].fields['task_file']==''
    _,first=p.prepare();stale=p.current;p.op('cancel',first['task_id'],{**first,'state':'cancelled','error':'task_cancelled','cancel_allowed':False});assert'取消済み'in p.current['source']
    p.action('new');p.display();p.action('prepare',{'generation':stale['form'].fields['generation'],'kind':'codex','task_file':'stale-version.md'},identity=stale);assert p.cached()['task']is None;_,second=p.prepare();old=p.current
    p.op('start',second['task_id'],{**second,'state':'queued'});assert'受付済み'in p.current['source']
    p.action('start');cached=p.cached();assert cached['task']['task_id']==second['task_id']and not cached['working']
    started=p.status(second['task_id'],'started');p.op('status',second['task_id'],started);assert'起動指示済み'in p.current['source'];assert p.current['form'].disabled('準備を取り消す')
    p.action('cancel');p.action('start',identity=old);p.cached();identity=p.current
    p.update();assert p.cached()['task']['task_id']==second['task_id'];assert p.current is identity
    p.binding=False;p.update();p.cached(valid=False)
    p.main=True;p.pane=uid();p.instance=uid();p.name='sdk-task';p.update();p.display();p.load_kinds()
    cached=p.cached();assert cached['task']is None and set(cached['retained_task_ids'])=={first['task_id'],second['task_id']}
    p.finish()
def late(p):
    old=p.current;r,value=p.prepare(file='old-task.md',hold=True)
    p.project_now=str(p.root/'second-project');Path(p.project_now).mkdir();p.update();p.display();assert p.cached()['working']
    p.reply(r,value);p.display();p.load_kinds();cached=p.cached();assert cached['task']is None and value['task_id']in cached['retained_task_ids']
    assert p.current['form'].fields['task_file']==''and'old-task.md'not in p.current['source']
    p.action('start',identity=old)
    p.action('prepare',{'generation':old['form'].fields['generation'],'kind':'codex','task_file':'stale.md'})
    assert p.cached()['task']is None
    p.finish()
def loss(p):
    _,value=p.prepare();p.action('start');p.display();r=p.read();assert r['method']=='task.start'
    # Real SDK CallOptions timeout, no manufactured OutcomeUnknown response.
    p.display();assert'結果を確認できません'in p.current['source']and p.current['form'].disabled('新しい作業ペインで開始')
    p.action('start');cached=p.cached();assert cached['task']['task_id']==value['task_id']and not cached['working']
    p.reply(r,{**value,'state':'queued'});started=p.status(value['task_id'],'started');p.op('status',value['task_id'],started);assert'起動指示済み'in p.current['source']
    p.finish()
def cancel_loss(p):
    _,value=p.prepare();p.action('cancel');p.display();r=p.read();assert r['method']=='task.cancel'
    p.display();assert '結果を確認できません'in p.current['source']
    assert p.current['form'].disabled('新しい作業ペインで開始'),'uncertain cancellation must block start'
    p.action('start');cached=p.cached();assert cached['task']['task_id']==value['task_id']and not cached['working']
    p.op('status',value['task_id'],value);assert p.current['form'].disabled('新しい作業ペインで開始')and not p.current['form'].disabled('準備を取り消す')
    cancelled={**value,'state':'cancelled','error':'task_cancelled','cancel_allowed':False};p.op('cancel',value['task_id'],cancelled);p.reply(r,cancelled)
    p.op('status',value['task_id'],cancelled);assert '取消済み'in p.current['source'];p.finish()
def unavailable(p):
    assert p.current['form'].disabled('指示を準備')and p.current['form'].disabled('新しい作業ペインで開始')
    p.action('prepare',{'generation':p.current['form'].fields['generation'],'kind':'codex','task_file':'task.md'});p.action('kinds');assert p.cached()['task']is None
    assert not any(r['method'].startswith('task.')for r in p.requests);p.finish()
def main():
    parser=argparse.ArgumentParser();parser.add_argument('rust');parser.add_argument('node');parser.add_argument('script');parser.add_argument('--case',choices=['flow','late','loss','cancel-loss','unavailable']);parser.add_argument('--language',choices=['Rust','Node']);a=parser.parse_args()
    commands={'Rust':[str(Path(a.rust).resolve(strict=True))],'Node':[str(Path(a.node).resolve(strict=True)),str(Path(a.script).resolve(strict=True))]}
    for language,command in commands.items():
        if a.language and language!=a.language:continue
        for name,scenario in [('flow',flow),('late',late),('loss',loss),('cancel-loss',cancel_loss),('unavailable',unavailable)]:
            if a.case and name!=a.case:continue
            with tempfile.TemporaryDirectory(prefix='soda-task-example-')as private:
                p=Peer.__new__(Peer)
                try:
                    Peer.__init__(p,command,private,name,features=name!='unavailable');scenario(p);print(f'task example {language} {name}: pass',flush=True)
                except Exception:
                    print(f'task example {language} {name}: FAILED',flush=True);raise
                finally:
                    if hasattr(p,'child'):p.close()
if __name__=='__main__':main()
