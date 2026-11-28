# タスク · 選択SSH先のGitを画面で点検し、端末へ戻る

## 実装方針

Bの通常Git brokerを既存OpenSSHのHTTP中継と既存Web Git画面へつなぎ、配布物で一連の操作を確認する。四つの差分は個別に検証でき、利用単位としては共同で受け入れるため、一つのworkと四つのローカルコミットで進める。通常Git producerとrunner、SSH実装を再利用する。検証・必要な独立点検の後、rootがチェックを更新しローカルコミットする。 [設計](design.md) [構造設計](architecture.md)

## 作業順序と依存関係

下の `依存:` に従う。T2冒頭では、T1のbrokerに四経路を通し、明示の完全Close監視を加える前に実muxの動作を観測する。T2で確定したWebの能力型とtransportをT3が使う。T4で配布候補を固定して結合を確認し、T4のコミット後にtest工程で別worktreeの起動を確認する。

## リスク / 留意点

- Bの通常認可は同じruntimeのcaller、現在のterminal actor、要求内のPJ世代を照合する。画面の観測区間外でPJが元に戻る変更と、同じパスの実体が要求間で連続することは設計上の保証範囲に含まれない。受入記録にこの境界を残す。 [設計の観測範囲](design.md#画面で読む閉じて戻る)
- Aのobserverが消えても進行済みOPENの結果を所有し、Aの退役とBの子回収・枠解放をそれぞれ確認する。正常なHalfCloseと完全Closeを区別する。遅延したブラウザー応答の破棄はBの子回収の証拠と区別する。 [取消の所有](architecture.md#処理フロー--シーケンス)
- 元repo、固定参照、稼働server/PTY、実state/資格情報は作業と検証から隔離する。対象経路で実装上の修正が必要ならその所有タスクの検証と独立点検を行い、候補を固定し直す。 [PJ規約](../../../AGENTS.md)

## テスト方針

- production sourceを各検証前に固定し、Rustのcargo実行は一担当に集約する。既存release targetで `cargo fmt -- --check` と `cargo test --release --locked` を使う。T1/T2は修正に直接関係する試験、結合候補では追加確認が必要な関連Rust試験のみに絞り、成立済みの同じ結果を引き継ぐ。前workの全server 1432件は重複実行しない。
- T2/T3は対象のWeb単体・画面試験だけを実行する。T4の固定候補でWeb全体unitと `pnpm --dir web build` を一回にまとめ、build内のtypecheckを証拠にする。生成assetを埋め込んだreleaseを実機器E2Eと関連回帰に使い、候補commit・asset・binaryの対応を記録する。
- ブラウザーE2Eは可視DOM・フォーカス・実際の送受信・端末出力を根拠にする。試験用のB直接接続はfixture作成とサーバー状態の確認に使う。不具合修正に伴う回帰試験では修正前の負対照の生出力を記録し、正対照のreleaseバイナリを保存して再利用する。 [E2E観測規約](../../conventions/e2e-observe-browser.md) [回帰試験規約](../../conventions/regression-negative-control.md)
- T1〜T3は独立 `taskcheck`。T4の配布E2E・文書と、タスク間の認可・取消・画面所有は `cross` で確認する。T4を検証・cross後にコミットし、test工程で作業フォルダ外の別worktreeにその固定コミットをチェックアウトして起動・対象経路のスモークを行い、`test-result.md` に記録する。同じ候補の単体・E2E結果は後段でも使う。work全体の最後に別コンテキストから全差分をレビューし、修正があれば修正差分を再レビューする。

## タスク

- [x] T1: Bの通常Git HTTPとbrokerで、現在のterminal actorと同じruntimeのcallerの組を受け入れる。設定PJを固定し、既存producerで読む。
      対象: `crates/server/src/runtime/http/files.rs::preflight`、`http/files/git.rs::{grant,request_owner,body_limit,git_error}` に四経路の分類・本文上限・既知エラーの共用入口、`runtime/git_history/{mod,broker}.rs::{Query::read,submit,run}` と両者の関連試験、実actor用の `bridge/service_tests.rs` のmodule宣言と配下の新規Git試験。参照は `runtime/files/inspection.rs::{inspection_binding,with_inspection}` と `bridge/realm.rs::WeakActor` / 根拠: research A1・A4・F1–F4、architectureの内部所有と共用入口
      依存: なし
      AC: AC1, AC2, AC3, AC4
      検証: 通常ログインと正規terminal actorの四読取り、同じsecretに対する別actorや他role、他runtime、actor無しbridge、PJ差替え・削除を、HTTP/brokerと隔離repoで確認する。子を保持中のactor失効と同realm再接続、既存枠の共有、settledまでの子回収と空き枠の復帰を関連Rust試験で確認する。これはB内部の所有の検証であり、A/B間のHTTP取消はT2で結ぶ。
      点検: taskcheck。callerと物理actor、PJ世代、共有枠と実子所有。

- [x] T2: 四POSTを機能広告と既存OpenSSH relayで通し、正規の応答・異常・取消をA/Bで扱う。
      対象: `crates/machines/src/control.rs::CAPABILITIES/Control::Hello`、`runtime/bridge/{service.rs,dispatch.rs::admit/path_allowed/serve,stream.rs::MuxStream,service_tests.rs}`、`runtime/http.rs::known_bridge_http_error`、`runtime/http/machines/relay.rs::{destination,admit,forward}`、`runtime/machines/proxy.rs::{Relay::enqueue,forward,request_once,response_body}`、実muxの停止中子を確かめる `runtime/git_history/broker.rs` のtest専用Tool注入補助、`web/src/machine-model.ts::machineCapabilities`、`web/src/machine-scope.ts::machineHttpAllowed` と関連試験 / 根拠: research A2・A3・F5–F7、architectureの完全Close観測
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC-I1
      検証: 冒頭で実mux・停止点のあるGit子を使い、通常完了、HalfCloseで応答できること、完全Closeで期限前に子が回収されるかを観測する。同じactorの別チャネルは維持する。既存IOで完全Closeの取消を保証できない場合はGit HTTPにだけ既存 `peer_end` を使う監視を足し、再検証する。Aでは機能広告あり/欠落、古いpin、許可外method/path、不正本文、Git固有の既知エラー、誤ったstatus/codeと応答上限、A先行期限とBの確定エラーを確認する。observer消滅をOPEN中とactive中に与え、OPEN結果の引取りとAの退役、完全Close・物理detachからBの子と枠の回復を分けて確認する。Web transportの機能制御は該当unitで確認する。
      点検: taskcheck。A/Bの許可・機能と応答、OPENから退役までの所有、Bの完全Closeと子回収。

- [x] T3: 選択先の同じbindingでGit画面の読み取りと閉鎖後の端末復帰を成立させる。
      対象: `web/src/client.ts::{gitRead,currentPaneStatus,summaryConnection}`、`web/src/components/WorkspaceSession.vue::{openGit,verifyGit,gitBindingValid,closeGit}`、`WorkspaceGit.vue::{read,keyboard,close}`、`web/src/App.vue::{restoreBinding,selectMachine,returnLocal}`、`web/src/machine-scope.ts::MachineTransport.capabilities` と対応するWeb単体・画面試験。参照はT2のWeb能力型と `MachineTransport` / 根拠: research A3・F8–F10、designの画面・復帰
      依存: T2
      AC: AC1, AC2, AC3, AC4, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      検証: 対応先と非対応先の入口、PJ未設定・空・非repo・取得不能、四結果と一致する表示、選択を変えた後や閉じた後の旧結果破棄を確認する。遅延中に物理世代・PJ・pane/run・フォーカスを変え、採用と復帰を誤らないこと、同じrunではTab/Shift+Tab・Escapeと入力遮断を経て元の端末へ戻ることを対象のWeb試験で確認する。ローカル確認の既定と元のGit操作も対象にする。
      点検: taskcheck。表示と接続の所有、遅延結果、statusの照合、入力とフォーカス。

- [x] T4: 配布Webを隔離した実OpenSSH/Git/PTYで操作し、利用手順と再検証入口を整える。
      対象: `scripts/machine_web_fixture.py::{main,set_project}`、`scripts/smoke_machine_ssh.py::ssh_environment`、新規の配布Web remote Git spec、`web/playwright.machine.config.ts`、`web/tests/{machine-workspace,git-integration}.spec.ts`、`scripts/smoke_terminal_git.py`、`scripts/smoke` のremote Git入口、`.aidev/config.yml::smokeCommands`、`docs/workspace-git.md` / 根拠: research A4・F11、architectureの配布確認
      依存: T3
      AC: AC1, AC2, AC3, AC4, AC5, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      検証: 同名のPJ/ファイル・重複UUIDと異なるGit内容のA/Bで、Bだけの履歴、コミット差分、部分PJ、両モードの全体・単一差分、同名の削除・未追跡をChromiumで確認する。狭幅とキー・貼付・スクロール中のPTY入力0、閉鎖後の同じrunの実出力、PJ変更・run変更・再接続後の旧結果の不採用を観測する。Gitの作業ツリー・index・参照の前後を比較する。実子と枠に関するT1/T2の証拠、Web unit/build・ローカルGit Web/TUI・既存マシン端末の関連回帰を添える。コミット後の固定候補スモークはtest工程で確認し、結果を `test-result.md` に記録する。
      点検: cross。配布E2E・利用文書と候補一致、四タスクを通じた所有と操作の確認。
