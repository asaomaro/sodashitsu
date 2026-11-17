<script setup lang="ts">
import {ref} from 'vue';
import type {AppOperationView,AppOperations} from '../app-operations';
const props=defineProps<{operation:AppOperationView;owner:AppOperations;disabled:boolean}>();
const message=ref('');
const statuses={queued:'受付済み',running:'処理中',succeeded:'完了',rejected:'拒否',uncertain:'結果に未確認の部分があります'};
const effects={none:'反映なし',enqueued:'受付済み（実行完了は未確認）',applied:'反映済み',unknown:'反映されたか不明'};
async function read(){try{message.value='';await props.owner.read(props.operation.id);}catch{message.value='結果を確認できませんでした。変更は再送していません。';}}
</script>
<template><section class="display-operation" aria-label="アプリ操作の結果">
 <strong role="status">{{operation.action}} · {{operation.sending?'送信中':operation.record?statuses[operation.record.status]:'結果未確認'}}</strong>
 <div>操作ID: <code data-app-operation>{{operation.id}}</code></div>
 <p v-if="operation.record">処理の反映: {{effects[operation.record.effect]}}</p>
 <p v-if="operation.uncertain||operation.error">結果不明や見つからない応答は、未実行の証明ではありません。変更は再送しません。</p>
 <p v-if="operation.record?.cleanup_incomplete">処理後の回収を確認できませんでした。</p>
 <pre v-if="operation.record?.result_json!==null&&operation.record?.result_json!==undefined" tabindex="0">{{operation.record.result_json}}</pre>
 <pre v-if="operation.record?.author_error" tabindex="0">{{operation.record.author_error}}</pre>
 <p v-if="message" role="alert">{{message}}</p>
 <div>自動照会 {{operation.polls}} / 30回<span v-if="!operation.automatic"> · 自動照会は停止しました</span></div>
 <button type="button" :disabled="disabled||operation.sending||operation.reading" @click="read">結果を確認</button>
</section></template>
