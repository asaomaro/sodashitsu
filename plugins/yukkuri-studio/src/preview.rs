pub fn preview_popup() -> &'static str {
    r####"<style>#artifact-popup{width:min(1100px,94vw);height:88vh;min-width:min(360px,94vw);min-height:min(240px,94vh);max-width:calc(100vw - 24px);max-height:calc(100vh - 24px);padding:12px;border:1px solid var(--soda-menu-border);border-radius:10px;background:var(--soda-bg);color:var(--soda-fg);resize:both;overflow:auto}#artifact-popup[open]{display:flex;flex-direction:column;gap:8px}#artifact-popup[data-maximized="true"]{position:fixed;inset:0;margin:0;width:100vw!important;height:100vh!important;max-width:none;max-height:none;border-radius:0;resize:none}#artifact-popup::backdrop{background:#0009}#artifact-popup header{display:flex;justify-content:space-between;align-items:center;gap:12px;flex-shrink:0}#artifact-popup header h1{overflow:hidden;text-overflow:ellipsis;white-space:nowrap;min-width:0}#artifact-popup .artifact-controls{display:flex;gap:8px;flex-shrink:0}#artifact-popup #artifact-status{margin:0;flex-shrink:0}#artifact-popup iframe{width:100%;height:auto;flex:1;min-height:0;border:0;background:white}</style><dialog id="artifact-popup" aria-labelledby="artifact-title"><header><h1 id="artifact-title">成果物を確認</h1><div class="artifact-controls"><button type="button" id="artifact-maximize" aria-pressed="false">最大化</button><button type="button" id="artifact-close">閉じる</button></div></header><p id="artifact-status" role="status"></p><div id="artifact-confirm" hidden><button type="button" id="artifact-ok">OK</button> <button type="button" id="artifact-cancel">キャンセル</button></div><iframe id="artifact-frame" title="成果物プレビュー" sandbox="allow-scripts"></iframe></dialog><script>
(()=>{
 const detailTabs=new Map(),drafts=new Map();
 let pendingSearch=null,searchTimer=null;
 function clearSearch(){pendingSearch=null;if(searchTimer!==null)clearTimeout(searchTimer);searchTimer=null;}
 const searchActions=new Set(['search','search-reset','search-page']);
 function searchFeedback(text,pending=false){
  const status=document.querySelector('[data-search-feedback]');if(status){status.hidden=!text;status.textContent=text;}
  const table=document.querySelector('.production-table-scroll:has(.production-table)');if(table){table.hidden=pending;table.setAttribute('aria-busy',String(pending));}
  const pages=document.querySelector('nav[aria-label="制作一覧のページ"]');if(pages)pages.hidden=pending;
 }
 let terminalHandle=null,terminalElement=null,terminalPane=null,terminalInteractive=false;
 function formKey(form){return [document.querySelector('[data-detail-project]')?.dataset.detailProject||'',form.dataset.sodaAction,form.dataset.formKey||'',form.elements.namedItem('operation')?.value||''].join(':');}
 function restoreField(form,field){const matches=[...form.elements].filter(e=>e.name===field.name);const e=field.type==='checkbox'?matches.find(e=>e.value===field.value):matches[0];if(e){if(field.type!=='checkbox')e.value=field.value;e.checked=field.checked;}}
 function saveDraft(form){if(!form?.dataset.sodaAction)return;drafts.set(formKey(form),[...form.elements].filter(e=>e.name&&e.type!=='hidden').map(e=>({name:e.name,value:e.value,checked:e.checked,type:e.type})));if(form.dataset.sodaAction==='search')searchFeedback('検索条件を変更しました。「検索する」で一覧に反映します。',!!pendingSearch);}
 document.addEventListener('input',e=>saveDraft(e.target.form));
 document.addEventListener('change',e=>saveDraft(e.target.form));
 function syncTerminal(){
  const slot=document.querySelector('[data-studio-terminal]'),notice=document.querySelector('[data-terminal-notice]');
  if(!slot){terminalHandle?.dispose();terminalHandle=null;terminalElement=null;terminalPane=null;terminalInteractive=false;return;}
  const toggle=document.querySelector('[data-terminal-input]');if(toggle){toggle.disabled=soda.features?.terminalInput!==true;toggle.checked=terminalInteractive;}
  if(slot===terminalElement&&terminalHandle){notice.textContent=terminalInteractive?'端末へ直接入力できます。':'閲覧用の端末です。必要なら「端末で入力する」を選んでください。';return;}
  if(slot.closest('[data-detail-panel]')?.hidden)return;
  terminalHandle?.dispose();terminalHandle=null;terminalElement=slot;terminalPane=slot.dataset.paneId;
  if(typeof soda.mount!=='function'){notice.textContent='このSodashitsuは端末埋め込みに未対応です。作業画面の端末を利用してください。';return;}
  terminalHandle=soda.mount('terminal',slot,{paneId:terminalPane,interactive:terminalInteractive});
  notice.textContent=terminalHandle?(terminalInteractive?'端末へ直接入力できます。':'閲覧用の端末です。必要なら「端末で入力する」を選んでください。'):'端末を表示できません。担当の状態を確認してください。';
 }
 function setupDetails(){
  const root=document.querySelector('[data-detail-project]');
  if(root){const active=detailTabs.get(root.dataset.detailProject)||root.dataset.detailActive||'progress';for(const panel of root.querySelectorAll('[data-detail-panel]'))panel.hidden=panel.dataset.detailPanel!==active;for(const button of document.querySelectorAll('.detail-toolbar [data-detail-tab]'))button.setAttribute('aria-pressed',String(button.dataset.detailTab===active));}
  syncTerminal();syncThumbnails();
 }
 document.addEventListener('change',e=>{if(e.target.matches('[data-terminal-input]')){terminalInteractive=e.target.checked&&soda.features?.terminalInput===true;terminalHandle?.dispose();terminalHandle=null;syncTerminal();}});
 function publicationMode(form){
  const mode=form?.querySelector('[data-publication-mode]'),label=form?.querySelector('[data-publish-time]');if(!mode||!label)return;
  const scheduled=mode.value==='scheduled',input=label.querySelector('input');label.hidden=!scheduled;input.disabled=!scheduled;input.required=scheduled;
 }
 document.addEventListener('change',e=>{if(e.target.matches('[data-publication-mode]'))publicationMode(e.target.form);});
 const quietActions=new Set(['navigate','select','detail-section','search','search-reset','search-page','artifact','audit-evidence','youtube-comments-page']);
 const commandActions=new Set(['manual-delivery','instruction','start-agent','job','youtube-draft-request']);
 const actionRequests=new Map();
 const feedback=document.createElement('div');feedback.id='studio-action-feedback';feedback.hidden=true;feedback.setAttribute('role','status');feedback.setAttribute('aria-live','polite');
 feedback.style.cssText='position:fixed;bottom:12px;left:12px;right:12px;z-index:20;padding:12px;border:2px solid var(--soda-accent);border-radius:8px;background:var(--soda-bg);color:var(--soda-fg);box-shadow:0 4px 16px #0005;white-space:pre-wrap;max-height:30vh;overflow:auto';const feedbackText=document.createElement('span'),dismiss=document.createElement('button');dismiss.type='button';dismiss.textContent='閉じる';dismiss.style.cssText='float:right;margin-left:12px';dismiss.addEventListener('click',()=>hideFeedback());feedback.append(dismiss,feedbackText);document.body.append(feedback);
 function fitFeedback(){const main=document.querySelector('main');if(main)main.style.paddingBottom=feedback.hidden?'':(feedback.getBoundingClientRect().height+24)+'px';}
 function hideFeedback(){feedback.hidden=true;fitFeedback();}
 window.addEventListener('resize',fitFeedback);
 function showFeedback(text,error=false){feedback.hidden=false;feedbackText.textContent=text;feedback.setAttribute('role',error?'alert':'status');feedback.style.borderColor=error?'var(--soda-error-fg)':'var(--soda-accent)';fitFeedback();}
 function actionKey(control){return control.tagName==='FORM'?'form:'+formKey(control):'button:'+control.dataset.sodaAction+':'+(control.dataset.sodaValue||'');}
 function busy(control,on){
  control.setAttribute('aria-busy',String(on));
  const buttons=control.tagName==='FORM'?control.querySelectorAll('button'): [control];
  for(const button of buttons){if(on){if(!button.hasAttribute('data-action-original-disabled'))button.dataset.actionOriginalDisabled=String(button.disabled);button.disabled=true;}else if(button.hasAttribute('data-action-original-disabled')){button.disabled=button.dataset.actionOriginalDisabled==='true';delete button.dataset.actionOriginalDisabled;}}
 }
 function commandProject(control){return control.tagName==='FORM'?control.elements.namedItem('project')?.value:control.dataset.sodaValue?.split(':')[0];}
 function commandBusy(control){const action=control.dataset.sodaAction;return commandActions.has(action)&&[...actionRequests.values()].some(r=>r.project===commandProject(control));}
 function restorePending(){for(const control of document.querySelectorAll('form[data-soda-action],button[data-soda-action]'))if(commandBusy(control)||[...actionRequests.values()].some(r=>r.key===actionKey(control)))busy(control,true);}

 function dispatch(control,action,data){
  if(searchActions.has(action)){
   hideFeedback();clearSearch();
   const form=document.querySelector('form[data-soda-action="search"]');if(form)drafts.delete(formKey(form));
   pendingSearch=crypto.randomUUID();searchFeedback('検索中…',true);
   searchTimer=setTimeout(()=>searchFeedback('検索の応答を待っています。接続状態を確認し、必要なら検索し直してください。',true),20000);
   try{if(soda.action(action,{...data,__studioSearchId:pendingSearch})===false)throw Error('検索を送信できません。接続状態を確認してください。');}
   catch(e){clearSearch();searchFeedback(e.message);}
   return;
  }
  if(action==='navigate'||action==='select')clearSearch();
  if(quietActions.has(action)){hideFeedback();soda.action(action,data);return;}
  if(commandBusy(control)){showFeedback('この動画への指示を送信中です。受付結果を待ってください。',true);return;}
  const key=actionKey(control);if([...actionRequests.values()].some(r=>r.key===key))return;
  const requestId=crypto.randomUUID(),label=(control.tagName==='FORM'?control.querySelector('button')?.textContent:control.textContent)?.trim()||'操作';
  const record={key,label,project:commandActions.has(action)?commandProject(control):null,form:control.tagName==='FORM'?formKey(control):null};actionRequests.set(requestId,record);busy(control,true);restorePending();showFeedback(label+'：送信中…');
  record.timer=setTimeout(()=>{if(actionRequests.has(requestId))showFeedback(label+'：応答を待っています。重複送信せず、担当の状態を確認してください。');},20000);
  try{const payload={...data,__studioRequestId:requestId};if(new TextEncoder().encode(JSON.stringify(payload)).length>8192)throw new Error('入力内容が送信上限を超えています。本文を短くしてから送信してください。');if(soda.action(action,payload)===false)throw new Error('操作を送信できません。画面の接続状態を確認してください。');}
  catch(e){finishAction({requestId,ok:false,message:e.message});}
 }
 function finishAction(result){
  const record=actionRequests.get(result.requestId);if(!record)return;clearTimeout(record.timer);actionRequests.delete(result.requestId);
  for(const control of document.querySelectorAll('form[data-soda-action],button[data-soda-action]'))if(actionKey(control)===record.key||record.project&&commandActions.has(control.dataset.sodaAction)&&commandProject(control)===record.project)busy(control,false);
  restorePending();
  if(result.ok&&record.form){drafts.delete(record.form);if(record.key.includes(':instruction:')){const form=[...document.querySelectorAll('form[data-soda-action]')].find(f=>'form:'+formKey(f)===record.key);if(form?.elements.namedItem('text'))form.elements.namedItem('text').value='';}}
  showFeedback(record.label+'：'+(result.ok?'受付完了':'失敗')+'\n'+result.message,!result.ok);
 }
 function submit(form){
  if(!form.reportValidity()){showFeedback('入力内容を確認してください。必須項目と予約公開日時を確認してください。',true);return;}
  const data={};for(const key of new Set(new FormData(form).keys())){const values=new FormData(form).getAll(key).filter(v=>typeof v==='string');data[key]=values.length>1?JSON.stringify(values):values[0];}
  if(['playlist-targets','playlist-memberships-save'].includes(form.dataset.sodaAction))data.playlistIds=JSON.stringify(new FormData(form).getAll('playlistIds'));
  dispatch(form,form.dataset.sodaAction,data);
 }
 document.addEventListener('click',e=>{
  const control=e.target.closest?.('button,a[data-soda-action]');
  if(!control||control.disabled)return;
  if(control.dataset.detailTab){e.preventDefault();hideFeedback();const root=document.querySelector('[data-detail-project]');if(root)detailTabs.set(root.dataset.detailProject,control.dataset.detailTab);setupDetails();return;}
  if(control.dataset.sodaAction){e.preventDefault();dispatch(control,control.dataset.sodaAction,{value:control.dataset.sodaValue??control.value??''});return;}
  if(control.tagName==='BUTTON'&&control.type==='submit'&&control.form?.dataset.sodaAction){e.preventDefault();submit(control.form);}
 });
 document.addEventListener('submit',e=>{if(e.target.dataset.sodaAction){e.preventDefault();submit(e.target);}});
 document.addEventListener('keydown',e=>{
  if(e.key!=='Enter'||e.isComposing||composing||e.keyCode===229||e.shiftKey||e.ctrlKey||e.altKey||e.metaKey)return;
  const input=e.target,form=input.form;
  if(input.tagName==='INPUT'&&['text','search','email','url','tel','number','password'].includes(input.type)&&form?.dataset.sodaAction){e.preventDefault();submit(form);}
 });
 const popup=document.getElementById('artifact-popup'),title=document.getElementById('artifact-title'),status=document.getElementById('artifact-status'),frame=document.getElementById('artifact-frame');
 let token=null,url=null,watch=null;
 let viewToken=null,viewChunks=[],viewBytes=0,viewExpected=0;
 let composing=false,pendingView=null,compositionFlush=null;
 document.addEventListener('compositionstart',()=>{
  composing=true;if(compositionFlush!==null){clearTimeout(compositionFlush);compositionFlush=null;}
 });
 document.addEventListener('compositionend',()=>{
  composing=false;
  compositionFlush=setTimeout(()=>{
   compositionFlush=null;
   if(!composing&&pendingView!==null){const html=pendingView;pendingView=null;updateView(html);}
  },0);
 });
 function updateView(html){
  if(composing||compositionFlush!==null){pendingView=html;return;}
  if(pendingSearch){
   const incoming=document.createElement('template');incoming.innerHTML=html;
   if(incoming.content.querySelector('form[data-soda-action="search"]')?.dataset.searchRequestId!==pendingSearch)return;
   clearSearch();
  }
  const main=document.querySelector('main'),control=document.activeElement;
  const action=control?.dataset?.sodaAction,value=control?.dataset?.sodaValue,localTab=control?.dataset?.detailTab;
  const focusedSummary=control?.tagName==='SUMMARY'?control.textContent:null;
  const form=control?.form,editing=['INPUT','TEXTAREA','SELECT'].includes(control?.tagName)&&form?.dataset.sodaAction;
  const fields=editing?[...form.elements].filter(e=>e.name&&e.type!=='hidden').map(e=>({name:e.name,value:e.value,checked:e.checked,type:e.type})):[];
  const start=control?.selectionStart,end=control?.selectionEnd;
  const previousProject=main.querySelector('[data-detail-project]')?.dataset.detailProject;
  const opened=new Map([...main.querySelectorAll('details')].map(d=>[(d.closest('[data-detail-panel]')?.dataset.detailPanel||'')+':'+(d.dataset.studioDetailsKey||d.querySelector('summary')?.textContent),d.open]));
  const oldScreen=main.querySelector('[data-studio-screen]'),screenName=oldScreen?.dataset.studioScreen,scrollTop=oldScreen?.scrollTop||0,scrollLeft=oldScreen?.scrollLeft||0;
  const oldTerminal=terminalElement;
  main.innerHTML=html;
  const nextTerminal=main.querySelector('[data-studio-terminal]');
  if(oldTerminal&&previousProject===main.querySelector('[data-detail-project]')?.dataset.detailProject&&nextTerminal?.dataset.paneId===terminalPane)nextTerminal.replaceWith(oldTerminal);
  else if(oldTerminal){terminalHandle?.dispose();terminalHandle=null;terminalElement=null;terminalPane=null;terminalInteractive=false;}
  for(const d of main.querySelectorAll('details')){const key=(d.closest('[data-detail-panel]')?.dataset.detailPanel||'')+':'+(d.dataset.studioDetailsKey||d.querySelector('summary')?.textContent);if(previousProject===main.querySelector('[data-detail-project]')?.dataset.detailProject&&opened.has(key))d.open=opened.get(key);}
  for(const f of main.querySelectorAll('form[data-soda-action]')){for(const field of drafts.get(formKey(f))||[]){restoreField(f,field);}publicationMode(f);}
  const searchForm=main.querySelector('form[data-soda-action="search"]');if(searchForm&&drafts.has(formKey(searchForm)))searchFeedback('検索条件を変更しました。「検索する」で一覧に反映します。');
  setupDetails();restorePending();
  const nextScreen=main.querySelector('[data-studio-screen]');
  if(nextScreen?.dataset.studioScreen===screenName&&previousProject===main.querySelector('[data-detail-project]')?.dataset.detailProject){nextScreen.scrollTop=scrollTop;nextScreen.scrollLeft=scrollLeft;}
  if(editing){
   const nextForm=[...main.querySelectorAll('form[data-soda-action]')].find(e=>e.dataset.sodaAction===form.dataset.sodaAction&&e.dataset.formKey===form.dataset.formKey&&e.elements.namedItem('operation')?.value===form.elements.namedItem('operation')?.value);
   if(nextForm){for(const field of fields){restoreField(nextForm,field);}
    publicationMode(nextForm);
    const next=[...nextForm.elements].find(e=>e.name===control.name&&(control.type!=='checkbox'||e.value===control.value));next?.focus?.({preventScroll:true});if(next?.setSelectionRange&&start!==null&&start!==undefined)next.setSelectionRange(start,end);}
  }else if(localTab){const next=[...main.querySelectorAll('.detail-nav [data-detail-tab]')].find(e=>e.dataset.detailTab===localTab);next?.focus({preventScroll:true});}
  else if(focusedSummary){const next=[...main.querySelectorAll('summary')].find(e=>e.textContent===focusedSummary);next?.focus({preventScroll:true});}
  else if(control?.tagName==='BUTTON'&&form?.dataset.sodaAction){const next=[...main.querySelectorAll('form[data-soda-action]')].find(e=>formKey(e)===formKey(form));next?.querySelector('button:not(:disabled)')?.focus({preventScroll:true});}
  else if(action){const next=[...main.querySelectorAll('[data-soda-action]')].find(e=>e.dataset.sodaAction===action&&e.dataset.sodaValue===value);next?.focus({preventScroll:true});}
 }
 const thumbnailCache=new Map(),thumbnailLoads=new Map(),thumbnailQueue=[],thumbnailFailed=new Map();let thumbnailObserver=null;
 function pumpThumbnails(){while(thumbnailLoads.size<2&&thumbnailQueue.length){const item=thumbnailQueue.shift();if(thumbnailCache.has(item.id)||thumbnailLoads.has(item.id))continue;const timer=setTimeout(()=>finishThumbnail(item.id,false),20000);thumbnailLoads.set(item.id,{timer,chunks:[],bytes:0});if(soda.action('thumbnail-load',{project:item.project,thumbnailId:item.id})===false)finishThumbnail(item.id,false);}}
 function syncThumbnails(){
  thumbnailObserver?.disconnect();thumbnailObserver=new IntersectionObserver(entries=>{for(const e of entries)if(e.isIntersecting){thumbnailObserver.unobserve(e.target);const id=e.target.dataset.studioThumbnail;if(!thumbnailCache.has(id)&&!thumbnailLoads.has(id)&&!thumbnailQueue.some(p=>p.id===id)&&Date.now()-(thumbnailFailed.get(id)||0)>30000)thumbnailQueue.push({id,project:e.target.dataset.thumbnailProject});}pumpThumbnails();},{root:document.querySelector('[data-studio-screen]'),rootMargin:'200px'});
  for(const img of document.querySelectorAll('img[data-studio-thumbnail]')){const cached=thumbnailCache.get(img.dataset.studioThumbnail);if(cached){img.src=cached.url;cached.at=Date.now();}else thumbnailObserver.observe(img);}
 }
 function finishThumbnail(id,ok){const r=thumbnailLoads.get(id);if(!r)return;clearTimeout(r.timer);thumbnailLoads.delete(id);
  if(ok&&r.bytes===r.expected){const url=URL.createObjectURL(new Blob(r.chunks,{type:r.mime}));thumbnailCache.set(id,{url,size:r.bytes,at:Date.now()});for(const img of document.querySelectorAll('img[data-studio-thumbnail]'))if(img.dataset.studioThumbnail===id)img.src=url;
   let bytes=[...thumbnailCache.values()].reduce((n,v)=>n+v.size,0);for(const [key,item] of [...thumbnailCache].sort((a,b)=>a[1].at-b[1].at)){if(thumbnailCache.size<=48&&bytes<=32*1024*1024)break;if(key===id)continue;URL.revokeObjectURL(item.url);thumbnailCache.delete(key);bytes-=item.size;}
  }else thumbnailFailed.set(id,Date.now());pumpThumbnails();
 }
 function thumbnailMessage(d){
  if(!d.type?.startsWith('studio-thumbnail-'))return false;const r=thumbnailLoads.get(d.id);if(!r)return true;
  if(d.type==='studio-thumbnail-start'){if(!Number.isInteger(d.bytes)||d.bytes<1||d.bytes>2*1024*1024||!['image/png','image/jpeg','image/webp'].includes(d.mime)){finishThumbnail(d.id,false);return true;}r.expected=d.bytes;r.mime=d.mime;r.chunks=[];r.bytes=0;}
  if(d.type==='studio-thumbnail-chunk'){try{const raw=atob(d.data),chunk=Uint8Array.from(raw,c=>c.charCodeAt(0));r.bytes+=chunk.length;if(!r.expected||r.bytes>r.expected)finishThumbnail(d.id,false);else r.chunks.push(chunk);}catch{finishThumbnail(d.id,false);}}
  if(d.type==='studio-thumbnail-end')finishThumbnail(d.id,true);
  if(d.type==='studio-thumbnail-error')finishThumbnail(d.id,false);
  return true;
 }
 window.addEventListener('pagehide',()=>{thumbnailObserver?.disconnect();for(const c of thumbnailCache.values())URL.revokeObjectURL(c.url);for(const r of thumbnailLoads.values())clearTimeout(r.timer);});
 function viewMessage(d){
  if(thumbnailMessage(d))return true;
  if(d.type==='studio-action-result'){finishAction(d);return true;}
  if(d.type==='studio-view'){updateView(d.html);return true;}
  if(d.type==='studio-view-start'){viewToken=d.token;viewChunks=[];viewBytes=0;viewExpected=d.bytes;return true;}
  if(d.type==='studio-view-chunk'){
   if(d.token===viewToken){const raw=atob(d.data);viewBytes+=raw.length;if(viewBytes<=4*1024*1024)viewChunks.push(Uint8Array.from(raw,c=>c.charCodeAt(0)));else {viewChunks=[];viewToken=null;}}
   return true;
  }
  if(d.type==='studio-view-end'){
   if(d.token===viewToken&&viewBytes===viewExpected){const bytes=new Uint8Array(viewBytes);let at=0;for(const chunk of viewChunks){bytes.set(chunk,at);at+=chunk.length;}updateView(new TextDecoder().decode(bytes));}
   viewChunks=[];viewToken=null;return true;
  }
  return false;
 }
 function release(){if(maximizePending||popup.dataset.maximized==='true')setMaximized(false);if(watch){clearInterval(watch);watch=null;}document.getElementById('artifact-confirm').hidden=true;frame.hidden=false;token=null;url=null;frame.removeAttribute('src');}
 function close(){popup.close();release();soda.action('preview-close');}
 const maximize=document.getElementById('artifact-maximize');
 let savedSize=null,maximizePending=false,maximizeTimer=null;
 function setMaximized(full,notify=true){
  if(notify&&full){
   if(typeof soda.maximize!=='function'||soda.features?.viewportMaximize!==true){status.textContent='Sodashitsuページを再読み込みしてください。外側の画面が最大化に未対応です。';return;}
   maximizePending=true;maximize.disabled=true;maximize.textContent='最大化中…';
   soda.maximize(true);
   if(maximizeTimer)clearTimeout(maximizeTimer);
   maximizeTimer=setTimeout(()=>{maximizePending=false;maximize.disabled=false;maximize.textContent='最大化';status.textContent='最大化の応答がありません。Sodashitsuページを再読み込みしてください。';},2000);
   return;
  }
  if(!full){maximizePending=false;if(maximizeTimer){clearTimeout(maximizeTimer);maximizeTimer=null;}maximize.disabled=false;if(notify&&typeof soda.maximize==='function')soda.maximize(false);}
  const previous=popup.dataset.maximized==='true';
  if(previous!==full){
   if(!full){delete popup.dataset.maximized;if(savedSize){popup.style.width=savedSize.width;popup.style.height=savedSize.height;}}
   else{savedSize={width:popup.style.width,height:popup.style.height};popup.dataset.maximized='true';}
  }
  maximize.textContent=full?'元のサイズ':'最大化';maximize.setAttribute('aria-pressed',String(full));
 }
 maximize.addEventListener('click',()=>setMaximized(popup.dataset.maximized!=='true'));
 document.getElementById('artifact-close').addEventListener('click',close);
 document.getElementById('artifact-cancel').addEventListener('click',close);
 document.getElementById('artifact-ok').addEventListener('click',()=>{document.getElementById('artifact-confirm').hidden=true;status.textContent='読み込んでいます…';soda.action('artifact-approve',{token});});
 popup.addEventListener('cancel',e=>{e.preventDefault();close()});
 document.addEventListener('keydown',e=>{if(e.key==='Escape'&&!e.isComposing&&popup.open){e.preventDefault();close();}});
 frame.addEventListener('load',()=>{if(url&&frame.getAttribute('src')===url){if(watch){clearTimeout(watch);watch=null;}status.textContent='内容を確認できます。';}});
 soda.onMessage(async d=>{
  if(d.type==='viewport-state'){const requested=maximizePending;maximizePending=false;if(maximizeTimer){clearTimeout(maximizeTimer);maximizeTimer=null;}maximize.disabled=false;setMaximized(d.maximized,false);if(requested&&!d.maximized)status.textContent='画面全体の最大化を開始できませんでした。ページを再読み込みして再度クリックしてください。';return;}
  if(d.type==='component-error'){const notice=document.querySelector('[data-terminal-notice]');if(notice)notice.textContent='担当の端末を利用できません。パネルの状態を確認してください。';return;}
  if(viewMessage(d))return;
  if(d.type==='start'){release();token=d.stream;title.textContent=d.title;status.textContent='読み込んでいます…';if(!popup.open)popup.showModal();return}
  if(d.stream!==token)return;
  if(d.type==='phase'){status.textContent=d.message;return}
  if(d.type==='size-confirm'){if(watch){clearInterval(watch);watch=null;}title.textContent=d.title;status.textContent='成果物は'+(d.bytes/1048576).toFixed(1)+'MiBです。設定した確認サイズ（'+d.limitMiB+'MiB）を超えています。表示しますか？';document.getElementById('artifact-confirm').hidden=false;frame.hidden=true;document.getElementById('artifact-ok').focus();return}
  if(d.type==='error'){if(watch){clearInterval(watch);watch=null;}status.textContent=d.message;return}
  if(d.type==='url'){
   if(typeof d.path!=='string'||!d.path.startsWith('/display-artifacts/')||!/^[a-f0-9]{64}$/.test(d.path.slice('/display-artifacts/'.length))){status.textContent='成果物URLが不正です';return;}
   title.textContent=d.title;status.textContent='表示を準備しています…';
   frame.hidden=false;url=new URL(d.path,location.href).href;frame.src=url;
   if(watch)clearTimeout(watch);
   watch=setTimeout(()=>{status.textContent='成果物の読み込みに時間がかかっています。閉じて再度開いてください。';},30000);
  }
 });
 setupDetails();
 soda.action('view-ready');
})();</script>"####
}
