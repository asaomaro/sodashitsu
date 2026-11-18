<script setup lang="ts">
import { ref } from 'vue';
import type { DisplayOperations,DisplayOperationView } from '../display-operations';
import EndOperationTracking from './EndOperationTracking.vue';
const props=defineProps<{operation:DisplayOperationView;owner:DisplayOperations;disabled:boolean}>();
const message=ref('');
const kinds={settings:'表示設定',action:'表示からの操作',dismiss:'表示を閉じる',report:'異常な表示の閉鎖'};
const statuses={queued:'受付済み',running:'処理中',uncertain:'結果に未確認の部分があります',succeeded:'完了',rejected:'拒否'};
const effects={none:'反映なし',applied:'反映済み',enqueued:'受け付け済み（実行完了は未確認）',unknown:'反映されたか不明'};
async function read(){message.value='';try{await props.owner.read(props.operation.id);}catch{message.value='結果を確認できませんでした。変更は再送していません。';}}
</script>
<template>
 <section class="display-operation" aria-label="表示操作の結果">
  <strong role="status">{{kinds[operation.kind]}} · {{operation.sending?'送信中':operation.record?statuses[operation.record.status]:'結果未確認'}}</strong>
  <div>操作ID: <code data-display-operation>{{operation.id}}</code></div>
  <div v-if="operation.target">ペイン {{operation.target.pane_id.slice(0,8)}} · 表示 {{operation.target.id.slice(0,8)}}</div>
  <p v-if="operation.record">処理の反映: {{effects[operation.record.effect]}}</p>
  <p v-if="operation.record?.result&&'preferences' in operation.record.result">{{operation.record.effect==='applied'?'保存した':'結果に記録された'}}スクリプト表示: {{operation.record.result.preferences.script_html_enabled?'許可':'禁止'}} · {{operation.record.result.changed?'変更あり':'変更なし'}}</p>
  <p v-if="operation.record?.cleanup_incomplete" class="error">処理後の回収を確認できませんでした。</p>
  <p v-if="operation.error||operation.record?.error" class="error">処理または結果の確認でエラーが報告されました。結果不明や見つからない応答は、未実行の証明ではありません。</p>
  <p v-if="message" role="alert">{{message}}</p>
  <div>自動照会 {{operation.polls}} / 30回<span v-if="!operation.automatic"> · 自動照会は停止しました</span></div>
  <button type="button" class="quiet" :disabled="disabled||operation.sending||operation.reading" @click="read">{{operation.reading?'確認中…':'結果を確認'}}</button>
  <EndOperationTracking v-if="operation.forgetAllowed" :disabled="disabled" :forget="()=>owner.forget(operation.id)" />
 </section>
</template>
