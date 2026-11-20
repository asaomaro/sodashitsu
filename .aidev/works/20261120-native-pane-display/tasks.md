# タスク · ペイン内 CLI の表示面

- [x] T1: 現在の実ペインrunを表示の所有者としてモデルに追加する。
  対象: crates/display/src/model.rs、crates/display/tests/model.rs、web/src/displays.ts、web/src/components/DisplaySurface.vue、web/tests/displays.test.ts
  依存: なし
  AC: AC1, AC2, AC4
  点検: 現行の拡張・ペインの所有境界とVueの受入DTO。
  検証: 別ペインの同名を独立して作成し、同じペインの別作者による同名setをConflictにする。現在のrunが自分の対象だけを操作・回収する。拡張の現在のDTOと実画面を保つ。ペイン作者の本文・資格・秘密を一覧へ含めない。
- [x] T2: pane.sockとsodactlの発行・一覧・更新・閉鎖を接続する。
  対象: crates/protocol/src/pane_invocation.rs、crates/protocol/src/pane_invocation/display.rs、crates/sodactl/src/{main,pane_invocation,pane_display}.rs、crates/server/src/runtime/{pane_invocation,panes,displays}/、scripts/smoke_pane_invocation.py
  依存: T1
  AC: AC1, AC2, AC4
  点検: UID・資源枠・ペイン資格・実行終了と受付の順番。
  検証: 実PTYの現在runからCLI成功、別ペイン・過去run・無資格を本文の前に拒否。認可後・受理前の途中本文を元run終了後に送って面ができないことと、受理後の応答だけを落として表示版が一つ残りCLIが再送しないことを別々の実ソケットで確認する。
- [x] T3: 利用者操作、版付きscriptデータ送信とカーソル待機を結線する。
  対象: crates/display/src/、crates/protocol/src/pane_invocation.rs、crates/protocol/src/pane_invocation/display.rs、crates/sodactl/src/pane_display.rsと同名フォルダ、crates/server/src/runtime/{pane_invocation,displays}/、scripts/smoke_pane_invocation.py
  依存: T1, T2
  AC: AC2, AC3, AC4
  点検: 対象の現在版・待機数・取消と回収・許可の失効。
  検証: setと同じ同期区間のカーソルと版から最初の操作を受け取る。画面を保持して待機ソケットだけを切り、前のカーソルから次の操作のみ待つ。listで得た旧版へのsend、版が置き換わった待機、上限、管理設定の解除と旧キューの消失を確認する。sendとwaitのwire契約、ソケット受付、CLIをこのタスクで追加する。
- [x] T4: 隔離配布ビルドと実Vueで動作を受け入れる。
  対象: .aidev/config.yml、scripts/smoke、scripts/smoke_pane_invocation.py、web/playwright.pane-display.config.ts、web/tests/pane-display.spec.ts、web/dist/assets/app.js、docs/{sodactl,display}.md、親台帳
  依存: T1, T2, T3
  AC: AC1, AC2, AC3, AC4
  点検: 全体点検とfresh review。
  検証: 実CLIと実TTYを開始し、通常ログインでserved Vueの表示・更新・操作値・run終端を照合する。画面の再接続では現在版だけを描画し、CLIの待機ソケット切断とは別に試す。画面の閉鎖とTTLは同じ版の閉鎖通知を受信。scriptの既定拒否、設定で許可したiframeのJSON受信、解除後の対象と待機データの消失、静的な端末と既存Rust/Node拡張の表示を確かめる。

## テスト方針

固定TypeScript版の操作順を参照し、現行のRustの本文・版・画面入力を実CLIと実PTYで照合する。現在の表示スモーク、配布Vueと既存拡張の回帰を使う。認可や版の不具合の回帰は、該当ガードだけを外した負対照を保存して採用する。
