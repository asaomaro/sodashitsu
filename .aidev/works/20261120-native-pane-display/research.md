# 調査 · ペイン内の表示と現在のRust画面

## 調査の問い

- Q1. TypeScript版のCLIと画面はどのサービスを共有し、操作待ちをどの単位で管理するか。
- Q2. Rust版で流用できる認可、所有、表示、画面と、追加する必要がある境界はどこか。
- Q3. 現在の画面に作者を追加した場合、本文、待機、閉鎖、認証をどの箇所で実機から観測できるか。

## 判明した事実

- F1. 固定TypeScript版 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/surface/methods/display.ts::registerDisplayMethods` はCLIのset・close・list・wait・features・sendと画面側の購読等を同じDisplayServiceへ渡す。 `packages/cli/src/commands/display.ts::runEvents` はリストで現在の通し番号・世代を得てからreadyを出す。 `packages/server/src/display/DisplayService.ts::wait` と `collect` は名前・カーソル・期限で有界な操作を返し、未読の出来事を待つ。上限は同 `packages/protocol/src/display.ts` の一つのペイン4、合計32。
- F2. 固定版の `packages/cli/src/commands/display.ts::openTransport` は実ペインのUnix窓口と、通常の認証が必要な接続を使う。固定版の `docs/sodactl.md`「安全の境界」は旧Unix窓口で申告した別ペインを照合しないことを明記する。Rustの `crates/server/src/runtime/pane_invocation.rs::connection` はkernel UIDの確認後に短いヘッダを読み、 `panes/hub.rs::invocation_slot` で実行中のペインrunと対応する資格を確認する。 `pane_invocation/question.rs::serve` には大きな本文より前に作者と有限枠を確保する同種の入口がある。
- F3. `crates/display/src/wire.rs::Command` はset・list・close・features・sendの名前、種類、本文、属性とJSONを検証する。 `crates/display/src/model.rs::Owner` は現在は拡張のrunを保持し、 `Model::set`・`prepare_send`・`prepare_action`・`close_owner` で同名、現行版、期限、所有とスクリプト許可を検証する。 `limits.rs` で本文2MiB、要求4MiB、合計32MiB、面数64、同時所有32、公平な更新とデータ量を定める。
- F4. `crates/server/src/runtime/displays/screen.rs::with_view_target` と `delivery.rs::MetadataFence` は現在の画面接続、Source、規約、拡張所有と版を照合する。 `body.rs::ContentBody::next_chunk` は本文を16KiB単位で送る度に版と権限を再検査する。 `mutations.rs::screen_action` は画面操作IDを予約し、現行のビュー・作者を通して拡張のイベントキューへ渡す。 `mod.rs::State::removed` は面とビューを同期して閉じ、 `Broker::announce` がガードの外から通知する。
- F5. `web/src/displays.ts::displayMetadata` は拡張のrun、ID、scopeを厳密に読む。 `web/src/components/DisplaySurface.vue` は作者の表示とたたむ・閉じる入力を持つ。 `20261116-native-extension-display` の実ブラウザー試験で、分離した本文、ビュー再接続、フォーカスと押し操作を確認済み。現在の作業は既存表示に端末の作者を足すため、操作コンポーネントと既存の出入りを使える。
- F6. TypeScript版の `docs/sodactl.md` 65〜69行には全方向と浮いた窓が記載される。現在のRustの `wire.rs::Set` が保持する配置はpanel/band、size、collapsedで、Vueで提示する既存の基本表示と対応する。高度なレイアウトは親T13.02で追跡済み。

## 影響範囲

現在の表示Model・runtime、Linuxのペイン資格とCLI、表示作者のVue DTO、served Vueの既存試験。拡張SDKのset結果、既存の認証済み画面・HTMLの隔離、TUIの別描画に関係するため、既存機能の試験を対照とする。

## 実現性とリスク

Rustには表示の本体、実ペイン資格、画面の所有と開始後の切断試験がある。拡張の認可を前提としているメタデータ、本文、データ送信と操作配送をまとめて追跡する必要がある。開始前と受理後の違いを、画面の版とCLI出力、操作の通し番号から確認できる。本文の大きな受け口と待機接続の枠を別に扱うと、未読・遅いデータの保持を有限にできる。

## 実装アンカー

- A1. 作者と版。 `crates/display/src/{model,wire}.rs` の `OwnerInfo`、 `Model::register_owner`、 `Command::from_value`。
- A2. 実ペインの資格と受理。 `crates/server/src/runtime/panes/hub.rs::invocation_slot`、 `panes/owner.rs::BindingRun`、 `pane_invocation/{question,project_read}.rs::serve`、 `crates/protocol/src/pane_invocation.rs::Request`、 `crates/sodactl/src/pane_invocation.rs`。
- A3. 実画面と制御。 `runtime/displays/{screen,body,view_api,delivery,mutations,mod}.rs` の `with_view_target`、 `ContentBody`、 `MetadataFence`、 `screen_action`、 `State::removed` と、 `web/src/displays.ts::displayMetadata`、 `DisplaySurface.vue`。
- A4. CLIの操作順。固定TypeScript版の `DisplayService.ensureQueue`・ `pushEvent`・ `collect`・ `wait`、 `commands/display.ts::runEvents`。
- A5. 通常配布。 `.aidev/works/20261116-native-extension-display/04-ui/test-result.md`、 `scripts/smoke --display`、 `scripts/smoke --pane-questions-web`。

## 実装時の注意

現在のNode/Rust拡張のrunと、実ペインのrunは別の権限。既存の表示の本文とイベントを作者名で直接検索すると、別作者の同名を誤読する。表示版・実ペイン・runの三つを窓口ごとに照合する。 `deliver` に渡す前の描画用メタデータとデータは旧バージョンを送らない境界を持つ。操作受付済みのジャーナルを作った後、OSや接続が途切れても、受付を別の同名表示へ移さない。

## 設計への申し送り

表示基盤は一つのまま、ペインrunの作者を実行資格の範囲で扱う。本文の読み取り・待機・通知の許可を、受理の同期境界から分ける。画面接続の切断とローカル待機の切断を別に試験する。旧側のサーバー探索、互換形式、配置の自動取捨選択は現在の入口へ追加しない。
