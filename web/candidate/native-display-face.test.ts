import {expect,it} from 'vitest';
import {faceInfo} from '../adopted/packages/web/src/display/faceInfo';
import {displayMetadata} from '../src/displays';
it('projects the native target and author without inventing numeric revisions or body metadata',()=>{
 const m=displayMetadata({pane_id:'11111111-1111-4111-8111-111111111111',id:'22222222-2222-4222-8222-222222222222',version:'33333333-3333-4333-8333-333333333333',name:'panel',owner:{run_id:'44444444-4444-4444-8444-444444444444',scope:'pane'},kind:'panel',format:'text',title:null,size:200,collapsed:false,expires_at_ms:null});
 const face=faceInfo(m);expect(face.version).toBe(m.version);expect(face.metadata.owner.run_id).toBe(m.owner.run_id);
 expect(face).not.toHaveProperty('rev');expect(face).not.toHaveProperty('bytes');expect(face).not.toHaveProperty('updatedAt');
});
