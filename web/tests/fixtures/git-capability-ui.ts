import {createApp,h,ref} from 'vue';
import WorkspaceSession from '../../src/components/WorkspaceSession.vue';
import type {MachineCapability} from '../../src/machine-model';
import type {Environment} from '../../src/client';

const capabilities=ref<MachineCapability[]>(['workspace-v1','terminal-v1','git-read-v1']);
const binding={};
const environment={binding:()=>binding,fetch:()=>new Promise<Response>(()=>{}),socket:()=>{throw Error('unexpected socket');},sleep:()=>new Promise<void>(()=>{})} as Environment;
createApp({setup:()=>()=>h(WorkspaceSession,{environment,capabilities:capabilities.value,graphLimitNotices:[]})}).mount('#session');
Object.assign(globalThis,{gitCapabilityFixture:{set(enabled:boolean){capabilities.value=enabled?['workspace-v1','terminal-v1','git-read-v1']:['workspace-v1','terminal-v1'];}}});
