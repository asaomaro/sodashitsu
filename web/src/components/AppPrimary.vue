<script setup lang="ts">
import {ref} from 'vue';
import type {AppFace} from '../app-views';
import type {DisplayClient} from '../display-client';
import DisplayFrame from './DisplayFrame.vue';
const props=defineProps<{face:AppFace;manager:DisplayClient;blocked:boolean;view?:boolean}>();
const emit=defineEmits<{close:[]}>();
const head=ref<HTMLButtonElement>(),problem=ref(false);
function escape(){if(!props.blocked&&head.value?.isConnected)head.value.focus();}
</script>
<template>
 <section class="app-face" :aria-label="face.title">
  <div class="app-face-heading">
   <button ref="head" class="quiet" :disabled="blocked" :aria-expanded="face.entry?!face.entry.collapsed:undefined" @click="face.entry&&manager.collapse(face.entry.metadata,!face.entry.collapsed)">{{face.title}}</button>
   <button class="quiet" :disabled="blocked" :aria-label="view?'ビューを閉じる':'アプリを閉じる'" @click="emit('close')">×</button>
  </div>
  <p v-if="face.reason" role="status">{{face.reason}}</p>
  <template v-else-if="face.entry&&!face.entry.collapsed">
   <p v-if="face.entry.error" role="status">{{face.entry.error==='focus_steal'?'フォーカスの移動が繰り返されたため、スクリプト表示を5分間停止しました。':'表示を読み込めませんでした。'}}<button v-if="face.entry.retryable" :disabled="blocked" @click="manager.retry(face.entry.metadata)">再読み込み</button></p>
   <div v-else class="app-face-content"><DisplayFrame :key="face.entry.instance" :entry="face.entry" :manager="manager" :blocked="blocked" :head="head" @escape="escape" @problem="problem=true" /></div>
  </template>
  <p v-if="problem" role="alert">操作を受け付けられませんでした。</p>
 </section>
</template>
