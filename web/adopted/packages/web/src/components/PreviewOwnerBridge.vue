<script setup lang="ts">
import { reactive } from 'vue';
import {usePreviewOwner,type PreviewOwnerProps} from '../../../../../src/components/usePreviewOwner';
const props=defineProps<PreviewOwnerProps>();
const owner=reactive(usePreviewOwner(props,{initialName:'web',initialPort:5173,retainRegistrationInput:true}));
</script>
<template><slot :owner="owner" /></template>
