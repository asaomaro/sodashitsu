<script setup lang="ts">
import { computed, ref } from 'vue';
import type { DisplayClient, DisplayView } from '../display-client';
import type { DisplayOperationView } from '../display-operations';
import { sameDisplay } from '../displays';
import DisplayFrame from './DisplayFrame.vue';
const props=defineProps<{entry:DisplayView;manager:DisplayClient;operations:readonly DisplayOperationView[];blocked:boolean}>();
const head=ref<HTMLButtonElement>(),problem=ref(false);
const contentId=computed(()=>`display-${props.entry.metadata.id}-content`);
const operations=computed(()=>props.operations.filter(op=>op.target&&sameDisplay(op.target,props.entry.metadata)));
function dismiss(){try{props.manager.dismiss(props.entry.metadata);}catch{problem.value=true;}}
function escape(){if(!props.blocked&&head.value?.isConnected)head.value.focus();}
</script>
<template>
 <section class="display-surface" :data-display-id="entry.metadata.id" :data-kind="entry.metadata.kind" :aria-label="entry.metadata.title||entry.metadata.name">
  <div class="display-heading">
   <button ref="head" class="quiet display-disclosure" :aria-controls="contentId" :aria-expanded="!entry.collapsed" :disabled="blocked" @click="manager.collapse(entry.metadata,!entry.collapsed)"><span aria-hidden="true">{{entry.collapsed?'▸':'▾'}}</span><strong>{{entry.metadata.title||entry.metadata.name}}</strong></button>
   <button class="quiet" :disabled="blocked" aria-label="表示を閉じる" @click="dismiss">×</button>
  </div>
  <div class="display-owner">{{entry.metadata.owner.extension_id}} · {{entry.metadata.owner.scope==='user'?'全体':'プロジェクト'}} · {{entry.metadata.owner.run_id.slice(0,8)}}</div>
  <div :id="contentId" :hidden="entry.collapsed" class="display-content" :style="entry.metadata.kind==='band'?{height:`${entry.metadata.size}px`}:undefined">
   <template v-if="!entry.collapsed">
    <p v-if="entry.error" class="display-error" role="status">{{entry.error==='focus_steal'?'フォーカスの移動が繰り返されたため、このペインのスクリプト表示を5分間停止しました。':'表示を読み込めませんでした。'}}<button v-if="entry.retryable" :disabled="blocked" class="quiet" @click="manager.retry(entry.metadata)">再読み込み</button></p>
    <DisplayFrame v-else :key="entry.instance" :entry="entry" :manager="manager" :blocked="blocked" :head="head" @escape="escape" @problem="problem=true" />
   </template>
  </div>
  <p v-if="problem" class="display-error" role="alert">操作を受け付けられませんでした。</p>
  <div v-for="op in operations" :key="op.id" class="display-operation" role="status"><span>操作 {{op.id.slice(0,8)}} · {{op.sending?'送信中':op.error||op.record?.status==='uncertain'?'結果未確認':op.record?.status==='succeeded'?(op.record.effect==='enqueued'?'受け付け済み':'完了'):op.record?.status==='rejected'?'拒否':'確認中'}}</span><button v-if="!op.automatic&&!op.sending" class="quiet" :disabled="blocked||op.reading" @click="manager.operations.read(op.id)">結果を確認</button></div>
 </section>
</template>
