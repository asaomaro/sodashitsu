<script setup lang="ts">
import type {AppFace} from '../app-views';
import type {Placement} from '../apps';
import type {DisplayClient} from '../display-client';
import AppPrimary from './AppPrimary.vue';
defineProps<{face:AppFace;placement:Placement;manager:DisplayClient;blocked:boolean}>();
const emit=defineEmits<{close:[]}>();
</script>
<template><div class="app-view-host" :data-placement="placement"><AppPrimary :face="face" :manager="manager" :blocked="blocked" view @close="emit('close')" /></div></template>
