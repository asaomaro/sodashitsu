# 調査: 既存Vueの採用判断

## 調査の問い
Q1 既存Vueにしかない機能と制御は何か。Q2 native-webを維持する方が良い領域はどこか。Q3 既存Vueを使うためのAPI/端末/state接続差は何か。Q4 残す独自画面候補は何か。Q5 実際に取り消す進捗は何か。

## 判明した事実
一次根拠と対象HEADは `primary-notes.md`。shell/sidebar/settings/theme/mobile/tab-pane操作について既存の機能範囲が広く、画面/制御の再実装を続ける理由にならない。既存制御6files172単体は今回PASS（`test-result.md`）、実WebとRust接続/全品質を保証しない。旧/新transportは認証URL・イベント・state・terminal rendererまで異なり、単純コピーによる製品切替はできない。

## 実装アンカー
- 固定TS packages/web/src/App.vue::template、screens/screens.ts::SCREENS、components/Sidebar.vue、SettingsDialog.vue、TabBar.vue、mobile/MobileShell.vue/ExtraKeys.vue、theme/ThemeController.ts。
- 固定TS client-core/src/net/Connection.ts::request/handleMessage、web/src/store/StoreAdapter.ts::applySnapshot、web/src/actions/ActionDispatcher.ts::movePaneToTab/movePaneToEdge。
- native web/src/App.vue、components/WorkspaceSession.vue、client.ts::Client、protocol.ts、terminal.ts。

## 実現性 / リスク
既存画面/store/actionの表示・入力・focus・計算を使い、注入する接続をnative current APIへ結ぶ案が有力。旧TS Connection/Node server/保存・認証形式を全部復活させない。nativeのaccepted/unknown/取消、run/接続世代、frame commitと入力所有を維持する。UI再利用に必要な投影と旧state互換は別物。

## designへの申し送り
接続差は利用操作ごとに追う。最初は通常認証→既存shell→workspace/tab/pane→native端末表示/入力→再接続の縦切りで実現性を証明する。次に既存利用単位ごとに切替え、動作/保護/試験/外観が揃った経路から重複UIを除去する。dummy成功や架空機能を出さない。既存を超える未知の保護を単純に捨てない。

## 採否の確定と検証へ渡す範囲
rootが会話/拡張承認/表示面/質問/通知/遠隔/ファイル/Git/端末周辺まで既存sourceを直読し、Rust内部調査と照合した。20利用単位の根拠・差・採否は `docs/migration/frontend-audit.md`。既存画面と制御を採用、nativeの受領/失効/unknownを保持し、接続済みの経路から重複UIを廃止する。全APIがすでに同等に動くという意味ではない。操作ごとのrequest/event/投影/失敗分類の詳細確定と実行はdesign/coding/testへ渡し、動かない画面を配布しない。

## 隔離した実現性確認
既存Vueとclient-core/protocolを古いdistではなく直接source aliasでViteブラウザビルドし、exit0/2.252秒。Node TSサーバは起動せず、出力は私有/tmpのみ。移行先の製品ソース/配布物は不変更。chunk>500kB警告あり。型検査/実接続成功ではない（test-result.md）。

## baselineの確認
既存source176b2025は2026-11-13、稼働フォルダ27d6075は2026-10-18の祖先commit。作業フォルダのHEADを「最新source」とみなさず、176b2025を維持する。古いcommitの一時archiveを確認用に作ったが、採用sourceにはしない。

## 未決定事項
独自画面候補WorkInspection/RegistrationEditorの利用者選択はpending。候補を除く既存機能再利用のdesign/codingは依存しない。既存APIとnativeAPIの個別接続は実装と対象試験で確定し、広いunknownを一括successへ変換しない。
