# 調査メモ · Vueで現在の会話を要約する

## F1 · 固定TypeScript版の操作

固定参照のTypeScript版は `/workspaces/sodashitsu-main-live-assistant-agents` の `176b20258b2082fa92b70abebc07e08e3023caef`。 `packages/web/src/components/ConversationWindow.vue` は対象または会話IDの変更で画面の世代を進め、表示を初期化し、要約モードでは保存済み結果を読む。生成はボタンで行い、更新・履歴からの再作成、更新時刻と古さ、部分要約、セッションの詳細を表示する。Escapeと閉じるボタンで元ペインに戻る。 `packages/web/src/components/AgentToolsSettings.vue` にエンジン・モデル・推論設定がある。

## F2 · 現在の会話を選ぶ

Rustの `crates/protocol/src/agent_summary.rs` は、対象のworkspace・pane・runに加えて会話エンジンと現行セッションIDを要求する。現行Rust Vueの `AgentObservation.vue` と `AgentClient` はペインとrunの変更を把握するが、画面観測とネイティブ報告済み会話IDは別物。ローカルの `/api/v1/agents/reported` はBの中継HTTPで利用できず、`agent_usage` の応答にも会話IDは含まれない。 `runtime/ws/conversation.rs` の通常WSと `panes/work_binding.rs` の `BindingScope::check_report`、`publish_report` を使えば、現行セッションだけを読み出し、最終送信まで接続、ソース、runの資格を保てる。推定した担当の表示からセッションIDを作る必要はない。

## F3 · 送信と取消

Rustの生成には最大120秒の実行があり、Vue `Client.control` の通常の返答期限は5秒。生成を同じ送信キューの後ろに残すとpingや端末制御が詰まる。送信と完了待ちを分け、表示中止のために既存の接続所有と実行取消を再利用できる箇所を確認する。新しい管理接続を常時持つ必要はない。

`runtime/ws/conversation.rs` は1本の管理WSに `Pending` を一つ持ち、受信側を破棄すると実行を所有する非同期処理が回収を開始する。UIだけの取消は実行の取消につながらない。元の管理WS上で発行した要求IDを照合して `Pending` を取り下げ、生成ジョブが実子孫を回収する経路を再利用できる。閉鎖やログアウトは既存のWS破棄を使う。クライアントの送信枠は先に返し、要約専用の期限まで結果を待てるようにする。

## F4 · 設定

現在のRustランナーでは空のモデルと推論設定をCLIの既定に委ねる。 `agent_summary/executor.rs` でエンジン別の推論値とモデル名を検査する。権限やモデルの利用可否は接続先で変わるため、固定TypeScriptの選び方を参照しつつ、Rust側で取得できる設定とCLI既定、明示モデルの実行結果を扱う。画面を開いただけでモデル利用が始まらないようにする。

旧版では `packages/server/src/agent/assistantModelProviders/claude.ts` が一時領域で初期化だけを行う。 `assistantModelProviders/codex.ts` は稼働中のCodexの管理ソケットで `initialize` と `model/list` だけを使い、接続できなければ `models_cache.json` を有界に読む。取得元・時刻と候補であることは `AgentToolsSettings.vue` で明示する。Rust版にはこのモデル列挙用アルゴリズムの既存移植はない。ソースとキャッシュの扱い、表示名と推論値の検査、件数・期限・読み取り上限の契約は固定コードを使って起こす。
