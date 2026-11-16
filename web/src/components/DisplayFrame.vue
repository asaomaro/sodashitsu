<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { FrameHost } from '../display-frame/host';
import type { DisplayAttachment, DisplayClient, DisplayView } from '../display-client';
const props=defineProps<{entry:DisplayView;manager:DisplayClient;blocked:boolean}>();
const emit=defineEmits<{escape:[];problem:[]}>();
const container=ref<HTMLElement>();let host:FrameHost|null=null,lease:DisplayAttachment|null=null,live=true;
onMounted(()=>{
 if(!container.value)return;
 host=new FrameHost(container.value,props.entry.metadata.format==='script-html'?'script':'static',{
  ready:()=>{if(live)lease?.ready();},
  action:value=>{if(live&&!props.blocked)try{lease?.action(value);}catch{emit('problem');}},
  escape:()=>{if(live&&!props.blocked)emit('escape');},
  failed:reason=>{if(live)lease?.failed(reason);},
 });
 lease=props.manager.attach(props.entry.metadata,host);
 host.setVisible(!props.blocked);
});
watch(()=>props.blocked,value=>host?.setVisible(!value));
onBeforeUnmount(()=>{live=false;lease?.close();lease=null;host?.close();host=null;});
</script>
<template><div ref="container" class="display-frame" :inert="blocked||undefined" /></template>
