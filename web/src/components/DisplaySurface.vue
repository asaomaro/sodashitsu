<script setup lang="ts">
import { computed, ref } from 'vue';
import type { DisplayClient, DisplayView } from '../display-client';
import type { DisplayOperationView } from '../display-operations';
import { sameDisplay } from '../displays';
import DisplayFrame from './DisplayFrame.vue';
import DisplayOperationStatus from './DisplayOperationStatus.vue';
const props=defineProps<{entry:DisplayView;manager:DisplayClient;operations:readonly DisplayOperationView[];blocked:boolean;collapsed?:boolean;visible?:boolean}>()
const emit=defineEmits<{toggle:[];drag:[PointerEvent];closing:[HTMLElement]}>();
const head=ref<HTMLButtonElement>(),problem=ref(false);
const contentId=computed(()=>`display-${props.entry.metadata.id}-content`);
const operations=computed(()=>props.operations.filter(op=>op.target&&sameDisplay(op.target,props.entry.metadata)));
const ownerLabel = computed(() => {
  const owner = props.entry.metadata.owner;
  if (owner.scope === 'pane') return 'ペイン';
  return `${owner.extension_id} · ${owner.scope === 'user' ? '全体' : 'プロジェクト'}`;
});
function dismiss(){try{props.manager.dismiss(props.entry.metadata);}catch{problem.value=true;}}
function escape(){if(!props.blocked&&head.value?.isConnected)head.value.focus();}
</script>
<template>
 <section class="display-surface" :data-display-id="entry.metadata.id" :data-kind="entry.metadata.kind" :aria-label="entry.metadata.title||entry.metadata.name" :style="entry.metadata.kind==='band'?{height:`${entry.metadata.size+65}px`}:undefined">
  <div class="display-chrome"><div class="display-heading"><button type="button" class="quiet display-grip" aria-label="表示面を移動" :disabled="blocked" @pointerdown.stop="emit('drag',$event)">⠿</button>
   <button ref="head" class="quiet display-disclosure" :aria-controls="contentId" :aria-expanded="!(collapsed ?? entry.collapsed)" :disabled="blocked" @click="emit('toggle')"><span aria-hidden="true">{{(collapsed ?? entry.collapsed)?'▸':'▾'}}</span><strong>{{entry.metadata.title||entry.metadata.name}}</strong></button>
   <button class="quiet" :disabled="blocked" aria-label="表示を閉じる" @click="dismiss">×</button>
  </div>
  <div class="display-owner">{{ownerLabel}} · {{entry.metadata.owner.run_id.slice(0,8)}}</div></div>
  <div :id="contentId" :hidden="(collapsed ?? entry.collapsed) || visible===false" class="display-content" :style="entry.metadata.kind==='band'?{height:`${entry.metadata.size}px`}:undefined">
   <template v-if="!(collapsed ?? entry.collapsed) && visible!==false">
    <p v-if="entry.error" class="display-error" role="status">{{entry.error==='focus_steal'?'フォーカスの移動が繰り返されたため、このペインのスクリプト表示を5分間停止しました。':'表示を読み込めませんでした。'}}<button v-if="entry.retryable" :disabled="blocked" class="quiet" @click="manager.retry(entry.metadata)">再読み込み</button></p>
    <DisplayFrame v-else :key="entry.instance" :entry="entry" :manager="manager" :blocked="blocked" :head="head" @escape="escape" @problem="problem=true" @closing="element=>emit('closing',element)" />
   </template>
  </div>
  <p v-if="problem" class="display-error" role="alert">操作を受け付けられませんでした。</p>
  <DisplayOperationStatus v-for="op in operations" :key="op.id" :operation="op" :owner="manager.operations" :disabled="blocked" />
 </section>
</template>
