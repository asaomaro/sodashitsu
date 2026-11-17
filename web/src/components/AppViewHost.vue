<script setup lang="ts">
import type {AppFace} from '../app-views';
import type {DisplayOperationView} from '../display-operations';
import type {Placement} from '../apps';
import type {DisplayClient} from '../display-client';
import AppPrimary from './AppPrimary.vue';
defineProps<{face:AppFace;placement:Placement;manager:DisplayClient;blocked:boolean;operations?:readonly DisplayOperationView[]}>();
const emit=defineEmits<{close:[]}>();
</script>
<template><div class="app-view-host" :data-placement="placement"><AppPrimary :face="face" :manager="manager" :blocked="blocked" :operations="operations" view @close="emit('close')" /></div></template>
