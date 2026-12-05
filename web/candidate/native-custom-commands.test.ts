import { describe, expect, it, vi } from 'vitest';
import { commandCatalog, commandResult } from '../src/custom-commands';
import { CommandPopupSession } from '../adopted/packages/web/src/term/CommandPopupSession';
import type { ConnectionPort } from '@sodashitsu/client-core';

const revision = 'e92d3875-3d1f-4c47-a398-8306c419b990';
describe('native custom command protocol', () => {
  it('accepts bounded public metadata and rejects executable text and invalid dimensions', () => {
    const base = {revision,problem:null,warning:null};
    expect(commandCatalog({...base,commands:[{id:'edit',type:'popup',width:'50%',height:20}]}).commands[0]?.width).toBe('50%');
    for (const command of [{id:'edit',type:'shell',command:'echo secret'}, {id:'edit',type:'pane',width:4}, {id:'edit',type:'popup',width:'01%'}])
      expect(() => commandCatalog({...base,commands:[command]})).toThrow();
    expect(() => commandCatalog({...base,commands:[{id:'same',type:'shell'},{id:'same',type:'pane'}]})).toThrow();
  });
  it('keeps an immediately finished pane separate from a created pane', () => {
    expect(commandResult({kind:'pane_finished'})).toEqual({kind:'pane_finished'});
    expect(() => commandResult({kind:'pane_finished',pane_id:revision})).toThrow();
    expect(() => commandResult({kind:'popup',launch_id:revision,pane_id:revision,run_id:revision,cols:1,rows:10})).toThrow();
  });
});

it('closes by launch identity while starting and never opens on a late success', async () => {
  let resolve!: (value: unknown) => void;
  const request = vi.fn((method: string) => method === 'command.run' ? new Promise(yes => { resolve = yes; }) : Promise.resolve({}));
  const session = new CommandPopupSession({conn:{request} as unknown as ConnectionPort,registry:{},term:{write() {},resize() {},onData:() => ({dispose() {}})}});
  const starting = session.start('popup','pane',80,24);
  const launch = (request.mock.calls[0] as unknown as [string,{launchId:string}])[1].launchId;
  session.close();
  expect(request).toHaveBeenCalledWith('command.popup_close',{popupId:launch});
  resolve({type:'popup',popupId:revision,runId:revision,launchId:launch,cols:80,rows:24});
  expect(await starting).toEqual({ok:false,abandoned:true});
  expect(session.isOpen).toBe(false);
});

it('retries close for the same launch when the first close races ahead of spawn', async () => {
  let resolve!: (value: unknown) => void;
  const request = vi.fn((method: string) => method === 'command.run' ? new Promise(yes => { resolve = yes; }) : Promise.reject(new Error('not found')));
  const session = new CommandPopupSession({conn:{request} as unknown as ConnectionPort,registry:{},term:{write() {},resize() {},onData:() => ({dispose() {}})}});
  const starting = session.start('popup','pane',80,24);
  const launch = (request.mock.calls[0] as unknown as [string,{launchId:string}])[1].launchId;
  session.close(); await Promise.resolve();
  resolve({type:'popup',popupId:revision,runId:revision,launchId:launch,cols:80,rows:24});
  expect(await starting).toEqual({ok:false,abandoned:true});
  expect(request.mock.calls.filter(([method]) => method === 'command.popup_close')).toHaveLength(2);
  expect(request).toHaveBeenLastCalledWith('command.popup_close',{popupId:launch});
});

it('does not send a close after local connection retirement and a late response', async () => {
  let resolve!: (value: unknown) => void;
  const request = vi.fn((method: string) => method === 'command.run' ? new Promise(yes => { resolve = yes; }) : Promise.resolve({}));
  const session = new CommandPopupSession({conn:{request} as unknown as ConnectionPort,registry:{},term:{write() {},resize() {},onData:() => ({dispose() {}})}});
  const starting = session.start('popup','pane',80,24);
  const launch = (request.mock.calls[0] as unknown as [string,{launchId:string}])[1].launchId;
  session.closeLocal();
  resolve({type:'popup',popupId:revision,runId:revision,launchId:launch,cols:80,rows:24});
  expect(await starting).toEqual({ok:false,abandoned:true});
  expect(request.mock.calls.filter(([method]) => method === 'command.popup_close')).toHaveLength(0);
});
