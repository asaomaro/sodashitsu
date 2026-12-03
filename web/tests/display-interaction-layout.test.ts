import { describe,expect,it } from 'vitest';
import { dockZoneAt,floatEdgeZoneAt } from '../src/display-pane-layout';
import { clampFloatRect,defaultFloatRect,keyAdjustFloatRect,resizeFloatRect,reconcileFloatOrder } from '../src/display-float-geometry';
describe('display layout interaction geometry',()=>{
 it('uses normalized edge distance, deterministic corner ties, and a separate float redock edge',()=>{
  const box={left:10,top:20,width:1000,height:500};
  expect(dockZoneAt(box,10,20)).toBe('top');expect(dockZoneAt(box,1010,520)).toBe('bottom');
  expect(dockZoneAt(box,510,270)).toBe('float');expect(dockZoneAt(box,9,20)).toBeNull();expect(dockZoneAt(box,510,270,false)).toBeNull();
  expect(floatEdgeZoneAt(box,25,270)).toBe('left');expect(floatEdgeZoneAt(box,30,270)).toBeNull();
 });
 it('clamps floating rectangles and keeps the opposite edge fixed when resizing',()=>{
  const area={w:800,h:500},initial=defaultFloatRect(0,600,area);expect(initial.w).toBe(600);expect(initial.h).toBe(300);
  expect(clampFloatRect({x:900,y:-2,w:300,h:150},area)).toEqual({x:500,y:0,w:300,h:150});
  const resized=resizeFloatRect({x:100,y:40,w:300,h:160},'nw',-20,-10,area);expect(resized.x+resized.w).toBe(400);expect(resized.y+resized.h).toBe(200);
  expect(keyAdjustFloatRect(initial,'move','ArrowLeft',true,area)?.x).toBe(initial.x-64);
 });
 it('does not cover an engaged floating surface with a newly opened one',()=>{
  expect(reconcileFloatOrder(['first'],['first','new'],'first')).toEqual(['new','first']);
 });
});
