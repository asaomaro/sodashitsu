"""Private test producer: real stdio protocol, no SDK/browser claim."""
import json,sys,time,uuid
from pathlib import Path
root=Path(__file__).parent

def read():
    line=sys.stdin.readline()
    if not line:raise EOFError('private transport closed')
    return json.loads(line)

def rpc(method,params=None,ok=True):
    request={'id':str(uuid.uuid4()),'method':method}
    if params is not None:request['params']=params
    print(json.dumps(request),flush=True)
    while True:
        value=read()
        if value.get('type')=='ext.result' and value.get('id')==request['id']:
            assert value['ok']==ok,'private reply success mismatch'
            return value.get('result') if ok else value['error']['code']

try:
    hello=read()
    assert hello['type']=='ext.hello'
    methods=['task.kinds','task.prepare','task.start','task.status','task.cancel']
    available=all(m in hello['methods'] for m in methods)
    assert not any(m in hello['methods'] for m in ['task.prompt','operator.list','desktop.open'])
    assert len(hello['events'])==8 and len(set(hello['events']))==8
    features=rpc('ext.features')
    assert all(m in features['methods'] for m in methods)==available
    panes=rpc('ext.panes')
    pane=next(p for p in panes if p['content']['kind']=='app')
    target={'pane_id':pane['id'],'instance_id':pane['content']['binding']['id']}
    params={**target,'kind':'codex','task_file':'task.md'}
    if not available:
        assert rpc('task.prepare',params,ok=False)=='unsupported'
        result={'available':False,'rejected':True}
    else:
        kinds=rpc('task.kinds',target)['kinds']
        assert [v['kind'] for v in kinds]==['claude','codex','muse','agy','copilot']
        assert all(v['available'] for v in kinds)
        ready=rpc('task.prepare',params)
        assert ready['state']=='ready' and ready['pane_id'] is None and ready['save_effect']=='none'
        ref={'task_id':ready['task_id']}
        queued=rpc('task.start',ref)
        assert queued['state']=='queued'
        end=time.monotonic()+8
        while True:
            status=rpc('task.status',ref)
            if status['state'] in ['started','failed','cancelled','unknown']:break
            assert time.monotonic()<end,'private status deadline'
            time.sleep(0.06)
        assert status['state']=='started' and status['save_effect']=='replaced' and status['run_id'] and status['pane_id']
        assert rpc('task.start',ref)==status
        assert rpc('task.cancel',ref)==status
        assert rpc('task.start',{'task_id':str(uuid.uuid4())},ok=False)=='task_not_found'
        another=rpc('task.prepare',params)
        assert another['task_id']!=ready['task_id'] and another['state']=='ready'
        cancelled=rpc('task.cancel',{'task_id':another['task_id']})
        assert cancelled['state']=='cancelled'
        assert rpc('task.start',{'task_id':another['task_id']})==cancelled
        result={'available':True,'started':True,'repeat':True,'cancelled':True,'pane_id':status['pane_id']}
    (root/'transport.json').write_text(json.dumps(result))
except Exception as error:
    # Fixed diagnostic only: never include incoming hello/replies/env/prompt.
    (root/'transport.json').write_text(json.dumps({'failed':type(error).__name__}))
for line in sys.stdin:pass
