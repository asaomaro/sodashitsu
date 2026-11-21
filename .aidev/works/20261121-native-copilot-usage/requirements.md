# 要件 · GitHub Copilot CLIのペイン別利用状況

## 背景と目的

Copilot CLIの現在の実行から、ファイルに記録された利用状況を通常ログインと接続先で確認できるようにする。親計画T8.08の利用状況を扱う。AICの単位とプレミアムリクエストを維持する。アカウント全体の枠は、この記録から提供できない。

## ユーザーストーリー

- US1 · Copilot CLIを使う人として、現在会話で記録された入力・出力・キャッシュ・推論と、最新のコンテキスト、AIC、プレミアムリクエストを同じペインの利用状況から確認したい。（AC1）
- US2 · 大きい会話や遠隔機器を使う人として、端末を操作しながら以前と別の実行の数字を見分け、読み続けている途中か上限まで進んだかを確認したい。（AC2、AC3）

## 対象範囲と既存入力

- TypeScript固定版 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/usage/copilotEvents.ts::CopilotEventsReader` と `copilotAdapter.ts::copilotUsageOf` が集計と読取りを定める。用例は `copilotEvents.test.ts` の追加読取り、改行境界、上限、ファイルの交換、リンク拒否。
- Rustの現在報告は `agent_report::ReportedEngine::Copilot`。記録の側は `crates/agent-usage/src/source/copilot.rs::{visit,matching_header}` が信頼できる実行先の `COPILOT_HOME` または既定HOMEを使い、UUIDの現在ファイル実体を参照する。
- ローカルの利用状況は `crates/server/src/runtime/http/agents.rs::usage`、共通処理は `runtime/agent_usage.rs::Broker` と `crates/protocol/src/agent_usage.rs::Reading`。現行HTTPの機器actor経由は拒否される。機器選択の現在WSで利用状況を読み、`runtime/ws/conversation.rs::deliver` と同じ接続・run・報告の境界を使う。実SSHは `scripts/smoke_agent_copilot_conversation.py` のA/Bと物理接続fixtureを参照する。ファイルの競合の発行前確認は同じ現在報告・run・scopeに従う。出力は記録上の数字・型で制限したモデル名・時刻に絞る。アカウント情報の取得とVueダッシュボードは親の別工程で扱う。

## 受け入れ基準

- [ ] AC1: 固定版の `session.usage_record.data.usage` で、(input,output,cacheRead,cacheWrite,reasoning) が (100,21,30,10,5) と (50,9,5,5,2) の2件を読む。通常入力100、出力30、キャッシュ読み35・書き15、推論7、総数180。最新のinput全体50と `maxPromptTokens=100` がコンテキストになる。 `totalPremiumRequests` のチェックポイント2と7から最後の7を返す。 `copilotUsage.totalNanoAiu` の1億と5000万は `credits` に数値 `amount=0.15` と文字列 `unit=aic` を返す。USD・アカウント枠・会話本文・ツール本文・任意のファイルパスの欄を結果に含めない。
- [ ] AC2: 最初の4MiB以内にAC1の1行目を置き、1MiBを超える行を挟んで4MiB境界をまたぐ位置に2行目、末尾に未完結の3行目を置く。段階的に読むと最初の累計は121、次の完結済みの累計は180、同じEOFで180を維持する。途中行に改行を追加すると1回だけ63を加えて243になる。記録の後に読み残しがある間はscanning、未完結末尾だけなら読み残しの扱いにしない。512MiBの境界でちょうど完結する行と境界外の次の行から、上限での `partial` と読取り停止、最後の数字の維持を確認する。交換後は新記録だけの総数17、短縮後の新しい完結行だけで総数11。リンクと別の開始IDでは利用量を返さない。
- [ ] AC3: `scripts/smoke_agent_copilot_conversation.py` の隔離サーバーに倣い、通常ログインのAはAC1の総数180、同じ会話UUIDを持つBには別の記録を置き総数97を返す。物理I/O中に報告を変えた場合と、発行直前にrunを変えた場合はいずれも `agent_changed` で利用量なし。Bが数値の応答を構成したあとに実SSHを切り、旧WSに数値が無く、新しいscopeからBの現在値が読めることを確認する。実際の物理読取りを2件保留して第3要求は満杯で拒否し、1件解除後に新しい要求が現在値を返す。多数のペインでも状態を有限に保ち、既存のClaude Code・Codexの利用状況とCopilotの会話・転送制限を確認する。
