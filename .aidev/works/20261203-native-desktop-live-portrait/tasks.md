# タスク — 作業状態と連動するネイティブ立ち絵

## 実装方針

[要件](requirements.md)、[設計](design.md)、[構造設計](architecture.md) に従う。監視、窓の操作、会話を開いて作業を続ける利用経路は一つの work で受け入れ、局所検証を挟んで段階的にコミットする。

## 作業順序と依存関係

下の `依存:` に従う。GET 監視を先に検証してから GTK を結線し、同じ配布候補で全経路と既存機能を確認する。

## リスクと留意点

- T1 の共有 WS の分類・接続世代・読取り専用性、T2 の watcher・tick・signal・子 wait の所有と閉鎖は、各タスクの独立 `aidev taskcheck` で点検する。T3 のテストと利用手順は全タスク後の cross で扱う。
- 実装担当 Terra は指定ファイルの読取り・編集を行い、変更範囲を報告して STOP する。root が差分を読んでコードを固定し、検証と必要な独立点検を完了してからチェック欄を更新、ローカルコミットし、作業ブランチへ push する。aidev、状態・チェック欄、実行、Git の操作は root が担当する。

## テスト方針

- 既存 release target を再利用し、`cargo test --release --locked` と `cargo fmt -- --check` を使う。通常の GTK 実行体は本 work の候補を `cargo build --release --locked -p sodashitsu-desktop-assistant --features native-ui --bin soda-desktop-assistant` で作る。サーバーと CLI は前 work の固定通常版を使用できる。再利用時は両方の実行体の由来・SHA・mode と、今回の製品ソースにビルド入力の差がないことを監査し、差があれば現候補から通常版を再構築する。
- 実行は隔離 state・port・構成ディレクトリ・セッション・X11 で行う。描画、状態、フォーカスは GTK の画素・AT-SPI・WM の観測、接続と副作用は立ち絵の実通信の tap と実 PTY を合否に使う。テスト用クライアントは前提操作やサーバー側確認に用いる。 [E2E 観測規約](../../conventions/e2e-observe-browser.md)
- 既存の不具合を修正して回帰試験を足す場合は、修正箇所だけを外した隔離対照を用い、製品バイナリを使う試験は対照版を再ビルドする。狙った assertion の失敗と生出力を残し、復元したソースの一致を確認する。 [回帰テスト規約](../../conventions/regression-negative-control.md)

## タスク

- [x] T1: 既存の専用会話 WS を再利用する GET 専用監視を実装する。
      対象: `crates/desktop-assistant/src/conversation.rs:2`、`crates/desktop-assistant/src/conversation/actions.rs:128,197,204,241,255,344`、`crates/desktop-assistant/src/conversation/status.rs`（新規）。契約の参照は `crates/protocol/src/desktop_conversation.rs:39,125,139,157` と `crates/server/src/runtime/desktop_conversation.rs:190,201`。根拠は research A3・A4、構造設計の共有 WS 境界。
      依存: なし
      AC: AC1, AC3, AC5
      検証: 現行 actions の関連テストと専用監視の WS fixture を実行する。直列 GET と限度、応答 ID/構造不正・未知エラー、通信断と再接続、旧応答の失効、認証拒否と停止、活動中の socket 回収を観測する。監視接続からの change・receipt・本文購読/取得は0件。
      点検: 独立 taskcheck。既存のエラー分類、呼出周期、会話本文と操作 coordinator の挙動を維持すること、および新監視の接続と応答の所有を点検する。

- [x] T2: live GTK 立ち絵を入口から結線し、表示・操作・独立会話の起動と回収を実装する。
      対象: `crates/desktop-assistant/src/main.rs:31,33,39,88,141`、`crates/desktop-assistant/src/linux/portrait_window.rs:16,48,76,91`、`crates/desktop-assistant/src/linux/live_portrait_window.rs`（新規）。接続と所有の参照は `preferences.rs:Store::device_id`、`linux/conversation_window.rs:run,dedicated_window` と `main.rs:Launcher::launch_verified`（いずれも同 crate の `src` 基準）。根拠は research A1・A2・A5・A6・A8、構造設計の GTK 所有。
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      検証: native-ui 関連の Rust テストと通常版ビルドを実行する。静的/明示 live CLI、閉鎖時の callback/monitor/worker 回収、GTK の状態と動き抑制、座標クランプ、正常観測が失効した場合の会話起動抑止と子 slot の解放を関連範囲で検証する。実 WM の合否は T3 で判定する。
      点検: 独立 taskcheck。GTK MainContext と worker の境界、認証と URL の親子一致、終了・遅延 callback・連打の競合、独立会話の存続、フォーカスと画面領域の扱いを点検する。

- [x] T3: 実 WM・GTK・WS・PTY の結合 smoke と利用手順を揃える。
      対象: `scripts/smoke_desktop_live_portrait.py`（新規）、`scripts/smoke:393`（既存静的経路を参照し live 経路を追加）、`docs/desktop-assistant.md`（立ち絵・接続先）。fixture の起点は `scripts/smoke_desktop_portrait.py:observe_drawing,main`、`scripts/smoke_desktop_conversation_actions.py:arm_gate,device,main`、`scripts/desktop_accessibility.py:Screen.observe` と [隔離 WM probe](evidence/research-wm-probe.json)。根拠は research A7・A8 と設計の受け入れ対応。
      依存: T1, T2
      AC: AC1, AC2, AC3, AC4, AC5, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      検証: 静的4素材の回帰に加え、実ログインした2インストールと通常 pane、実専用 PTY の状態遷移と担当交代、未知/旧応答・失効・再接続を観測する。WM とコンポジタありの実 GTK で画素、透明、非活性表示、マウスとキーでの移動・取消・再クランプ、抑制と再表示、連打と起動失敗・子回収、close/reopen を確認し、非コンポジット表示も確認する。既存の会話と通常 PTY の継続、立ち絵からの変更要求0件・本文要求0件を tap と PTY で確認する。
      点検: 全タスク後の cross。観測条件と配布候補の対応を確認し、通常利用の入口、接続・認証、ラベル、移動、動き抑制と閉鎖を利用手順に反映する。

## 着地

全タスク後に cross を行い、coding 承認後にコミット済みの別 worktree と固定通常配布物で正式な smoke および結合検証を行う。続けて実装と別コンテキストによる fresh 最終レビューを実施し、修正時は関連検証と差分の再レビューを行う。aidev の strict 検査を通し、`--no-ff` で main へ統合して push する。受け入れ証跡に合わせ、固定進捗 `T10.01.portrait-live` と親台帳を同期する。
