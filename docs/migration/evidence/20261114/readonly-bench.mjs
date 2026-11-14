import fs from 'node:fs/promises';
import {syncBuiltinESMExports} from 'node:module';
const stats={};
for(const method of ['readFile','lstat','realpath','readdir']){
 const orig=fs[method]; fs[method]=async function(...args){const key=method;stats[key]=(stats[key]||0)+1;const r=await orig.apply(this,args);if(method==='readFile')stats.readBytes=(stats.readBytes||0)+Buffer.byteLength(r);return r;};
}
syncBuiltinESMExports();
const base='/workspaces/yukkuri-work/.soda/plugins/yukkuri-studio-0.22.4-290ca031ccf2b8cd/';
const {load}=await import(base+'model.mjs');
const {completionState}=await import(base+'completion.mjs');
const {youtubeView,playlistView}=await import(base+'youtube-feedback.mjs');
const {thumbnailDescriptor}=await import(base+'thumbnails.mjs');
const {readPlaylistRouting,applyPlaylistRouting}=await import(base+'playlist-routing.mjs');
const root='/workspaces/yukkuri-work';
async function bench(name,fn){for(const key of Object.keys(stats))delete stats[key];const cpu=process.cpuUsage(),t=performance.now();const r=await fn();const c=process.cpuUsage(cpu);console.log(JSON.stringify({name,ms:performance.now()-t,cpuMs:(c.user+c.system)/1000,...stats}));return r;}
let s=await bench('load',()=>load(root));
s=await bench('completion cold',()=>completionState(root,s));
await bench('completion warm',()=>completionState(root,s));
await bench('list metadata all projects',async()=>{const routing=await readPlaylistRouting(root);await Promise.all(s.projects.map(async p=>{applyPlaylistRouting(p,routing);p.youtube=await youtubeView(root,p);p.thumbnail=await thumbnailDescriptor(root,p);}));});
await bench('playlists',()=>playlistView(root));
