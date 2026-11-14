import os,time,json,datetime,statistics
from pathlib import Path
out=Path('/tmp/soda-resource-audit')
hz=os.sysconf('SC_CLK_TCK'); ids=[8095,8841,12638,12685,12709,12733]; rows=[]; snapshots=[]
def read(pid):
 p=Path('/proc')/str(pid)
 try:
  s=(p/'stat').read_text(); f=s[s.rfind(')')+2:].split(); status=(p/'status').read_text(); io={k:int(v) for k,v in (l.split(':') for l in (p/'io').read_text().splitlines())}
  sm={k:int(v.strip().split()[0]) for k,v in (l.split(':') for l in (p/'smaps_rollup').read_text().splitlines() if ':' in l)}
  return dict(pid=pid,ppid=int(f[1]),ticks=int(f[11])+int(f[12]),rss_kib=int(f[21])*os.sysconf('SC_PAGE_SIZE')/1024,pss_kib=sm.get('Pss'),private_kib=sm.get('Private_Clean',0)+sm.get('Private_Dirty',0),threads=int(f[17]),fds=len(list((p/'fd').iterdir())),io=io)
 except (OSError,ValueError):return None
start=time.monotonic(); prev={}; last=start
for i in range(25):
 now=time.monotonic(); cur={pid:r for pid in ids if (r:=read(pid))}; rec={'utc':datetime.datetime.now(datetime.timezone.utc).isoformat(),'elapsed':now-start,'processes':[]}
 for pid,r in cur.items():
  if pid in prev:r['cpu_pct']=(r['ticks']-prev[pid]['ticks'])/hz/(now-last)*100;r['read_bytes_sec']=(r['io']['read_bytes']-prev[pid]['io']['read_bytes'])/(now-last);r['write_bytes_sec']=(r['io']['write_bytes']-prev[pid]['io']['write_bytes'])/(now-last);r['rchar_sec']=(r['io']['rchar']-prev[pid]['io']['rchar'])/(now-last)
  rec['processes'].append(r)
 rows.append(rec); (out/'samples.json').write_text(json.dumps(rows,indent=2)); prev=cur;last=now
 if i%6==0:print('sample',i,'elapsed',round(now-start),flush=True)
 if i<24:time.sleep(5)
for pid in ids:
 rs=[p for row in rows for p in row['processes'] if p['pid']==pid]; cpu=[r['cpu_pct'] for r in rs if 'cpu_pct'in r]
 print(json.dumps(dict(pid=pid,cpu_avg=statistics.mean(cpu),cpu_max=max(cpu),rss_start_mib=rs[0]['rss_kib']/1024,rss_end_mib=rs[-1]['rss_kib']/1024,rss_max_mib=max(r['rss_kib']for r in rs)/1024,pss_end_mib=rs[-1]['pss_kib']/1024,private_end_mib=rs[-1]['private_kib']/1024,fds=rs[-1]['fds'],rchar_kib_sec=statistics.mean(r['rchar_sec']for r in rs if 'rchar_sec'in r)/1024,read_kib_sec=statistics.mean(r['read_bytes_sec']for r in rs if 'read_bytes_sec'in r)/1024,write_kib_sec=statistics.mean(r['write_bytes_sec']for r in rs if 'write_bytes_sec'in r)/1024)))
