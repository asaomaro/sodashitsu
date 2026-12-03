# タスク：ペインの表示面を配置し、端末と併用する

## 実装方針

作者が面を出し、利用者が配置を選んで再利用し、同じ端末へ戻る経路を一つのworkで通す。共有契約、基本配置と保存、浮動と入力、配布物での結合検証を段階的に着地させる。各タスクの確認後にコミットし、作業ブランチにpushする。 [仕様](design.md) [構造設計](architecture.md) [実装アンカー](research.md#影響範囲と実装アンカー)

## 作業順序と依存関係

下の `依存:` に従い直列で進める。契約を確認してから通常面を結線し、同じ配置と可視性の処理に浮動・入力操作を足す。正例を固定して検証している間は、対象のRust・Vueソースを変更しない。負対照では別途保存した入力・正例を使い、編集担当を止めてからrootが対象条件だけを一時変更し、実ビルド・失敗の確認後に元のbytes・modeと全入力SHAへ復元する。T1の共有契約・順序、T2の保存・選択・renderer回収、T3の入力所有・フォーカスはタスクごとに独立点検する。T4の結合テストと文書は全タスク後の `cross` で点検する。結合で見つかった移動時の選択修正は保存・状態に触るため、決定D7に従いT4 taskcheckも掛ける。

## リスク / 留意点

- 実装担当は当該タスクのソースを変更する。rootが一次資料照合、固定候補の作成と検証、チェック欄・工程記録、Git操作を受け持つ。現行stateと稼働系は使わず、隔離state・ポート・作者を用意する。
- 固定TypeScriptの `fitAxis`、`dockZoneAt`、`defaultFloatRect` は一次照合した計算を現行型に適応する。420px以下の本文への到達とワイドへの復元を保つ。現在の作者run内で配置を復元し、別のrunへ持ち越さない。同じ設定キーでも操作中の版・購読・runは再照合する。 [決定 D3・D4](decisions.md#d3-配置の記憶を現在の作者runまでに限定する)
- 現在の本文を出す集合と設定上の開閉を区別する。非表示で旧rendererを失効し、同版再表示では既存のclosed→readyの順で登録する。appの主面・明示ビュー、遠隔時の無配信、スクリプト許可・冷却、TerminalPaneの同run同一性を維持する。 [本文の寿命](design.md#本文と端末の寿命)

## テスト方針

- 既存release targetと依存環境を再利用する。Rustは対象を絞った `cargo test --release --locked`、整形は `cargo fmt -- --check` を使う。T1はRustの共有契約・モデル・ペインソケット・管理購読・CLIと、Vueの型・metadata decoderの関連確認。T2は既存Vue環境の関連unitと型検査。T3は関連unitと型検査、Vueの必要なビルドを通し、assetsを含む通常の `soda`、`sodactl` と既存Linux WebView実行物を固定する。中間タスクで同じ配布ビルドや全量テストを重ねない。
- T4は正例の固定バイナリ、埋込assetsの一致、通常拡張のRust・Node SDKと実PTY内CLIを使う。実ChromiumでDOM・フォーカス・寸法・そのブラウザーのフレームおよび実PTY入力を照合する。テスト用WSや明示fakeのfixtureは前提作成・部品検証に使い、実画面・認可の証拠は実経路から得る。GTK/Wryは既存hostで共有Vueの表示操作と端末復帰を実行する。通常ブラウザーで保存復元を検証し、incognito hostを再起動した後の永続性は扱わない。 [ブラウザーE2E規約](../../conventions/e2e-observe-browser.md)
- 負の対照は回帰修正と、別作者・旧操作の資格、同版closed→readyと旧renderer、表示操作から端末への入力漏れなどの壊れやすい境界に絞る。正例の入力、ソースのバイトとモード、実行物を先に固定・保存する。対象の条件だけを外し、必要な再ビルドの成功と同じ試験が期待箇所で失敗することを生出力で残す。復元後はソースのバイトとモードの一致を確認し、同じ入力と保存した正例で成功を再確認する。 [負対照の規約](../../conventions/regression-negative-control.md)
- T4のコミット後は固定した候補でコミット済みの外部worktreeから正式スモークを通し、test工程に受入記録を残す。`cross` と正式検証を通した差分を新しいコンテキストで最終レビューし、修正があれば関係する検証と独立再レビューを行う。strict検査後、PRを経由せず履歴を保ってmainへマージし、mainもpushする。 [リポジトリの進め方](../../../AGENTS.md)

## タスク

- [x] T1: 作者がCLIと通常拡張から初期位置を指定して面を出せるようにする。`dock`・`edge` の任意指定と不正入力を共有検査し、Set/Listと管理metadataに含める。管理購読の発行順を現在の有界indexに保持し、更新・閉鎖・再作成に結線する。Vueのdecoderまで現在契約を通し、CLIの引数検査、所有・ソケットの共通入口、発行順の維持と回収を重点検証する。
      対象: `crates/display/src/wire.rs::Set::parse`、`crates/display/src/types.rs::Kind`、`crates/display/src/model.rs::Metadata,Model::set,Model::list`、`crates/sodactl/src/pane_display.rs::set_params`、`crates/server/src/runtime/pane_invocation/display.rs::parse_body`、`crates/server/src/runtime/displays/pane_author.rs::Broker::pane_command`、`crates/server/src/runtime/displays/mod.rs::State::{installed,metadata,removed}` と同`delivery.rs`、`web/src/displays.ts::displayMetadata`、各関連テスト。根拠: research A1, A2, A3、architecture「インターフェース / データモデル」
      依存: なし
      AC: AC1, AC2, AC5
- [x] T2: 通常のペインで、四辺のパネルと上下の帯をメニューで選び、面をたたんでトレイから開けるようにする。作者初期値、設定に明示した既定、面・側の記憶と消去を結線し、同じ作者の再作成や再読込で復元する。発行順、同側選択、420pxの縦並びと幅を戻したときの選択を実装する。可視性をDisplayClientの回収・再登録へつなぎ、同じTerminalPaneで実領域が変わる構造を維持する。保存・配置計算と旧rendererが再使用されないことを関連unitと型検査で確認する。
      対象: `web/src/display-layout-preferences.ts`、`web/src/display-pane-layout.ts`（新規）、`web/src/components/WorkspaceSession.vue::displays,displayAnchors`、`web/src/components/PaneView.vue::ordinary` と同`DisplaySurface.vue,DisplayFrame.vue,DisplaySettings.vue,TerminalPane.vue`、`web/src/app-views.ts::ordinaryFaces`、`web/src/display-client.ts::DisplayClient`（slotとresource処理）、`web/src/style.css`、`web/tests/display-client.test.ts` と新規の配置・設定unit。根拠: research A3–A6、architecture「コンポーネント / モジュール」、決定 D2–D4
      依存: T1
      AC: AC2, AC3, AC4, AC5, AC7, AC-I1, AC-I2
- [x] T3: 通常ペインで見出しD&Dとつまみのポインター・キー操作を使い、浮動面を位置・大きさ・重なりまで調整して端末へ戻れるようにする。T2の配置操作を共用し、確定・取消、選択・版・購読の交代、フォーカスと入力の所有を結線する。キーだけで開く・選ぶ・動かす・たたむ・現在runへ戻るところまで通す。既存スクリプト面と通常貼り付けの境界を関連unit・型検査で確認し、配布用正例を固定して結合ケースへ渡す。
      対象: `web/src/display-pane-layout.ts`（T2の配置計算と操作）、`web/src/components/PaneView.vue` と通常面の操作部品・浮動ホスト（追加先）、`web/src/components/DisplaySurface.vue`、`web/src/display-focus.ts::DisplayFocus`、`web/src/components/TerminalPane.vue::focus,fit`、`web/src/components/WorkspaceSession.vue::choose,inputBlocked,input`、`web/tests/display-focus.test.ts` と操作の関連unit。根拠: research A3–A5, A8、architecture「処理フロー / シーケンス」、決定 D4
      依存: T2
      AC: AC2, AC3, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
- [x] T4: 固定した配布物で実ペインCLI、通常Rust・Node SDK拡張、実Chromium、既存GTK/Wryの結合ケースを用意して実行する。配置・復元・作者交代・遠隔からの復帰・本文回収・端末復帰を、画面と実PTY、現在の管理応答で判定する。所有・入力・rendererに必要な負の対照を記録する。作者指定、メニューとキーボード、設定の消去・失敗、提供画面と保存寿命を利用文書に反映し、固定候補で動くスモークと共に別worktreeの正式検証へ渡す。
      対象: `web/src/components/PaneView.vue::moveFace,chooseFace`（結合で見つかった選択修正・D7）、`web/tests/display-layout-live.spec.ts`（追加の実配布経路）、`web/tests/{pane-display,display-browser,display-ui,display-frame,apps-ui}.spec.ts`、`web/playwright.pane-display.config.ts`、`scripts/smoke_pane_invocation.py`、`scripts/smoke_desktop_webview.py`（既存host起動の基点）、`scripts/smoke`（固定成果物の入口）、`.aidev/config.yml`（正式スモーク指定が必要な場合）、`crates/extension-sdk/examples/display.rs` と `packages/extension-sdk/examples/display.mjs`（実拡張の起点）、`docs/display.md`、`docs/sodactl.md`。根拠: research F14, F15, A7、design「受け入れ基準との対応」
      依存: T3
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5

- [x] T5: 最終レビューR1で見つかった帯のトレイ到達とcompactの高さ予算を修正する。帯の一時選択をpanelから分離し、wide/compactの共通配分と辺別の有界scrollに結線する。広幅で隠れた帯の再表示、パネル選択維持、390pxでの上下帯合計1/3と別帯への本文到達を実CLIで検証し、固定配布物の正負比較と正式smokeへ反映する。状態/計算の修正として独立taskcheckを掛け、修正差分を最終R2で再点検する。
      対象: `web/src/display-pane-layout.ts::paneLayout`、`web/src/components/PaneView.vue::chooseFace,toggleFace,ordinary-bands`、`web/tests/display-layout.test.ts`、`web/tests/display-layout-live.spec.ts`、`scripts/smoke::--display-layout-fixed`、`docs/display.md`、通常生成assetsと検証記録。根拠: review R1、決定D8・D9、design「配置と通常操作」
      依存: T4
      AC: AC2, AC3, AC7, AC-I1, AC-I2, AC-I5
