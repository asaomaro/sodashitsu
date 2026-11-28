# タスク · ローカル・SSH端末へのファイル転送

## 実装方針

ファイルを選んで現在の端末で使うまでを一つのworkに保つ。共有受信の契約を先に固め、SSHの入口、Vueの利用経路、隔離環境での結合検証を積み上げる。作業単位ごとに検証と必要な独立点検を済ませてから、rootがローカルコミットする。

AC欄は [requirements.md](requirements.md) の「完了条件」（AC1〜AC5）と「相互作用の受け入れ基準」（AC-I1〜AC-I5）を参照する。実装契約は [design.md](design.md)、責務と所有は [architecture.md](architecture.md) を正典とする。

## 作業順序と依存関係

下の `依存:` に従う。protocolの共通型を保存の作業に含め、WSがその契約を使える状態で次へ渡す。結合検証は配布Vueと実サーバーの両方が揃った時点で行う。

## リスク / 留意点

- 保存のclaimと実renameを別々に認可する。受信終了や返信喪失でpermitを返さず、workerの実終了・settlementを待つ。返信を受け取れなかったcommitは自動再送しない。
- Bの4×256KiB窓に処理中・ACK待ちを含め、workerの `Part` は最大64KiBの独立したバッファにする。遅いストレージ待ちをWSの受信処理から外す。
- 取消・20秒・対象失効・期限内の途中失敗を別の終了理由とする。pickerと取消のowned focusを狭く許し、通常キーの送り先は実textareaと同じrunに固定する。
- 元repo、固定TS、稼働server・PTY・実state・実資格情報は隔離試験の対象外。既存のビルドtargetを再利用し、作業ごとの全量target複製を避ける。

## テスト方針

- 経路別に実保存先・バイトと受理順を確認する。ローカルはA、SSHはB。空ファイル・空白・引用符・日本語・同名、8件・合計／一件256MiBの境界、フォルダ・不正wire、8192バイトの貼付予算を組み合わせる。非対応capabilityとpane外dropでは送信が無いことをブラウザーで観測する。
- 失効の試験では物理切断、認証・run・選択・フォーカスの交代、begin ACK前取消、実rename後のcommit応答喪失、実送信直前の失効を分ける。生きた同じ対象での20秒と明示取消はパスを貼らず後続入力を解放し、失効は古い後続入力も破棄する。期限内の失敗は既知先頭列だけを貼り、unknown・late応答から貼付や再送が生じないことを確認する。
- ブラウザーの描画、フォーカス、実送受信フレームをE2Eの判定に使い、PTYで実bracketed pasteと前後のキー、Enterを押すまで実行されないことを照合する。Chromiumの実OS pickerでキーによる確定・取消・再選択と漏れを確認する。通常入力・テキスト／画像pasteを回帰確認する。不具合修正に回帰テストを足す場合は負の対照も実行する。
- 実転送の所要時間をbegin、本文、commitから応答、最終貼付で計測する。速い経路と絞った経路を記録し、速度不足時も20秒で無貼付になることを確認する。容量境界の局所試験と、実転送・workerのバッファ所有の確認を併用する。
- タスクごとに変更範囲の試験を行う。全体試験の結果が揃った同じ差分では重複実行を避け、固定した候補を元の作業フォルダ外のworktreeで起動してスモークを行う。横断点検 `cross` の後も、別コンテキストの新規最終レビューと必要な修正の再レビューを行う。

## タスク

- [x] T1: 通常ファイルのremote型を追加し、ローカルHTTPとSSHに使う保存入口を共通化する。ファイル専用のLocal/Remote owner、claim・renameの二段認可、Part入力口と実settlementを所有するBrokerを実装する。
      対象: `crates/protocol/src/dropped_file.rs::FileName/DropDirectory/declared_length` と同モジュールの `remote`（新規）、`crates/server/src/runtime/dropped_files/ingress.rs::Broker::receive/Owner/Saved`、`dropped_files/storage.rs::save/stream`、`panes/work_binding.rs::BindingScope::publish_run`、`http/dropped_file/tests.rs` / 根拠: research A1, A2, A3, A9
      依存: なし
      AC: AC1, AC3, AC4
      検証: canonicalな名前・長さと実Partの境界、claim後の実rename拒否、publish後の失効、ローカルとの単一permit共有、切断と回収を確認する。
      点検: taskcheck。認可、保存と効果・permit所有。

- [x] T2: 対応capabilityとA/Bの入力境界、Bの一画面一stageと4件窓を結ぶ。begin ACK前から取消を受け、Part待ち・settlementをWS受信から分離し、成功応答の物理書込みまで認可する。
      対象: `crates/machines/src/control.rs::CAPABILITIES`、`crates/server/src/runtime/bridge/{service,stdio}.rs`、`machines/proxy/websocket.rs::check_browser_input/websocket_input_bytes/exchange`、`ws.rs::Method/large_relay_input/client_message_bytes`、`ws/dropped_file.rs`（新規）、`ws/publication.rs::queue/Queued::flush`、`dropped_files/ingress.rs::StreamingSave` の実settlement通知と対応試験、`bridge/service_tests/clipboard.rs`（試験パターン） / 根拠: research A2, A3, A4, A6, A9
      依存: T1
      AC: AC1, AC3, AC4, AC-I1, AC-I2
      検証: frame・message・method別上限、正常・不正な相関IDとoffset、独立Part・4件窓、begin ACK前取消、遅いworker中のping／pane ACK／cancel、物理応答の認可を確認する。
      点検: taskcheck。wire・WS stageと返信の所有。

- [x] T3: Vueでドロップとキーボード操作できるpickerをローカル／SSHの一つの入力jobに結ぶ。未選択pane、固定エージェント端末、取消・結果表示、専用request IDの退役、確定先の一括貼付を実装する。
      対象: `web/src/client.ts::inputDroppedFile/inputEntry/prepareFile/pump/request`、`web/src/dropped-file.ts::readDroppedFile/droppedFilePath/droppedFilePaste`、`web/src/components/{TerminalPane,PaneView,WorkspaceSession,AgentTerminalWindow}.vue`、`web/src/main.ts`、`web/src/machine-model.ts::machineCapabilities` / 根拠: research A6, A7, A8
      依存: T2
      AC: AC1, AC2, AC3, AC4, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      検証: 有界束と貼付予算、欠番なく予約したIDと遅延応答、貼付送信時のtimer／取消終了、選択とowned focusの失効、20秒・明示取消での同じrunへの解放を局所試験する。
      点検: taskcheck。接続、描画runと入力・フォーカスの所有。

- [x] T4: 隔離環境で配布ChromiumからローカルとSSH先の実PTYまで検証し、利用案内と再実行できるスモーク入口を整える。
      対象: `web/tests/{terminal-dropped-file,machine-clipboard,terminal-clipboard}.spec.ts`（既存E2Eの起点）、新規 `web/tests/machine-file-transfer.spec.ts` と `web/tests/native-file-picker.spec.ts`、native picker用の検証helper、`scripts/machine_question_fixture.py::main`、`scripts/smoke_machine_ssh.py::ssh_environment/Peer.serve`、`scripts/smoke` と `.aidev/config.yml::smokeCommands`、`docs/web.md` と `docs/machine-bridge.md`、実OS検証で発見した `web/src/components/TerminalPane.vue` の所有focus復帰および `web/src/terminal.ts::NativeDisplay.apply/modes` の1004再適用と対応unit、`crates/server/src/runtime/dropped_files/ingress.rs::StreamInput` の閉じた送信で期限・失効理由を保持する修正と対応試験 / 根拠: research A8, A9, F18, F19, F20
      依存: T3
      AC: AC1, AC2, AC3, AC4, AC5, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      検証: 実OpenSSHクライアントと隔離Paramiko受け口、実Bのbridge/server、実PTYを使う。配布assetと保存バイトを確認し、ブラウザーで全フローと回帰・性能を観測する。スモークを既存のランナーに登録する。
      点検: テスト・スモーク入口・文書の差分はcross。実OS検証で発見したfocus復帰・1004再適用の製品修正と、閉じたPart/Complete送信の期限・失効分類修正はT4の実装差分として独立taskcheckを掛ける。T3の追加drop修正はcrossとfresh最終レビューで確認する。
