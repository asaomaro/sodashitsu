<script setup lang="ts">
import {ref} from 'vue';
import type {AppOperationView,AppOperations} from '../app-operations';
import EndOperationTracking from './EndOperationTracking.vue';
const props=defineProps<{operation:AppOperationView;owner:AppOperations;disabled:boolean}>();
const message=ref('');
const statuses={queued:'受付済み',running:'処理中',succeeded:'完了',rejected:'拒否',uncertain:'結果に未確認の部分があります'};
const effects={none:'反映なし',enqueued:'受付済み（実行完了は未確認）',applied:'反映済み',unknown:'反映されたか不明'};
const reasons:Record<string,string>={
 conflict:'現在の対象または宣言が変わりました。候補を更新して選び直してください。',
 target_changed:'対象の実行または構成が変わりました。現在の対象を確認してください。',
 not_found:'対象が見つかりません。現在の一覧を確認してください。',
 unauthorized:'認証または画面接続が失効しました。接続を確認してください。',
 busy:'処理が混み合っています。現在の状態と操作結果を確認してください。',
 invalid_input:'対象または入力が現在の条件を満たしていません。選択内容を確認してください。',
 persistence_failed:'保存処理を完了できませんでした。実際の反映状態と操作IDを確認してください。',
 cleanup_incomplete:'処理後の回収を確認できませんでした。',
 closed:'処理または接続が終了しました。操作IDの結果を確認してください。',
 unavailable:'処理を利用できませんでした。接続と現在の対象を確認してください。',
 deadline:'結果の確認期限に達しました。実行済みの可能性があるため変更を再送しません。',
 not_sent:'拡張への配送を完了できませんでした。現在の状態を確認してください。',
 queue_rejected:'処理の受付を完了できませんでした。現在の状態を確認してください。',
 author_error:'拡張が操作の失敗を報告しました。実行済みの部分がある可能性があります。',
};
function reason(code:string){return Object.hasOwn(reasons,code)?reasons[code]!:'処理を完了できませんでした。現在の状態と操作IDの結果を確認してください。';}
async function read(){try{message.value='';await props.owner.read(props.operation.id);}catch{message.value='結果を確認できませんでした。変更は再送していません。';}}
</script>
<template><section class="display-operation" aria-label="アプリ操作の結果">
 <strong role="status">{{operation.action}} · {{operation.sending?'送信中':operation.record?statuses[operation.record.status]:'結果未確認'}}</strong>
 <div>操作ID: <code data-app-operation>{{operation.id}}</code></div>
 <p v-if="operation.record">処理の反映: {{effects[operation.record.effect]}}</p>
 <p v-if="operation.record?.error">{{reason(operation.record.error)}}</p>
 <p v-if="operation.uncertain||operation.error">結果不明や見つからない応答は、未実行の証明ではありません。変更は再送しません。</p>
 <p v-if="operation.record?.cleanup_incomplete">処理後の回収を確認できませんでした。</p>
 <pre v-if="operation.record?.result_json!==null&&operation.record?.result_json!==undefined" tabindex="0">{{operation.record.result_json}}</pre>
 <pre v-if="operation.record?.author_error" tabindex="0">{{operation.record.author_error}}</pre>
 <p v-if="message" role="alert">{{message}}</p>
 <div>自動照会 {{operation.polls}} / 30回<span v-if="!operation.automatic"> · 自動照会は停止しました</span></div>
 <button type="button" :disabled="disabled||operation.sending||operation.reading" @click="read">結果を確認</button>
 <EndOperationTracking v-if="operation.forgetAllowed" :disabled="disabled" :forget="()=>owner.forget(operation.id)" />
</section></template>
