<script setup lang="ts">
import { computed, inject, onBeforeUnmount, watch } from 'vue';
import { NotificationControllerKey } from '../injection.js';
const props=defineProps<{paneId:string;noticeKey:string}>();
const controller=inject(NotificationControllerKey,null);
let release:(()=>void)|undefined;
watch(()=>[props.paneId,props.noticeKey],()=>{release?.();release=controller?.retainSummary(props.noticeKey);},{immediate:true});
onBeforeUnmount(()=>release?.());
const headline=computed(()=>controller?.summaryText(props.noticeKey));
</script>
<template>
 <p v-if="headline" class="notification-headline" @click.stop>{{ headline }}</p>
</template>
<style scoped>
.notification-headline{margin:.3em 0;white-space:normal;overflow-wrap:anywhere;font-size:.95em}
</style>
