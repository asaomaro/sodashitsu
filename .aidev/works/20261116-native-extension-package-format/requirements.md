# 要件: Rust/Node拡張の現在パッケージ形式と作成

## 背景 / 課題
native親T7のRust SDK/Node SDKが完了した（Node SDK着地85b59cd）。現在は実行先の絶対パスを個別登録する必要があり、作者がコードと必要ファイルをまとまった配布物として作成・検査する入口がない。利用者はRust backend・JS拡張はNode据え置き・Rust拡張対応と、全taskをaidevで自律継続/各task local commit/最後に履歴をそのままpushする方針を承認済み。旧Node版の初回引継ぎ/互換readerは不要。charter.mdは存在せず、本workは親T7のcurrent manifest/packに対応する。

## 目的 / ゴール
作者がRust/nativeまたはNode拡張と必要なファイルを、絶対パスや実行環境の秘密を埋めずに現在形式の配布物として作り、利用者がコードを実行せず内容・要求権限・対象環境と整合性を検査できる状態にする。導入・有効化へ渡せる検証済み契約を確立する。

## ユーザーストーリー
- US1: 拡張作者として、RustバイナリまたはNodeスクリプトと必要ファイルをまとめたい。導入先ごとの絶対パスを作者が調整せず配布するため。（AC1, AC2, AC4）
- US2: 利用者として、配布物の内容・権限・整合性・実行対象を実行せず確認したい。意図しない実行やファイル脱出を避け、明示承認前の判断材料を得るため。（AC1, AC3, AC5）
- US3: 保守者として、現行の登録・承認/SDKと結線できる単一契約と試験を持ちたい。後続導入時に別の互換形式/二重schemaを増やさないため。（AC2, AC6, AC7）

## スコープ
### 対象
- Rust/nativeとNode拡張の現在manifest、必要ファイルと検証値を持つ可搬配布物、厳密な有限codec/検証。
- 作者のsourceフォルダから配布物を作るCLIと、配布物を実行せず内容・metadata/必要権限/対象環境を検査するCLI。
- 読取/書込に有限予算を置き、パス脱出・symlink/特殊ファイル・不正/重複/破損・出力上書きや競合を安全に扱う。
- 現在Entry/権限/ビュー契約とSDK実例への適合、作成/検査の型・IO・実CLIと恒久smoke、作者手順と未提供範囲の明記。
### 対象外
- 実行先へのinstall/update/enable/disable/remove、導入台帳・登録への永続反映、実行時の失効/整合性再検証。これらは本契約に依存する次workとして直ちに継続する。
- 業務service routing、残るVue/CLI/TUI/desktop/media・全機能移行。親T7以降に残す。
- npm/registry公開、遠隔取得・署名/作者認証・OS sandbox、任意のinstall/build hookや依存の自動インストール。
- 旧manifest/bundle/保存形式のreader・alias/救済/コンバーター組込み、Nodeから別JS runtimeへの変更。
- 他OS実機/正式PSS/CPU/latency受入。本workは検証できたOS/範囲だけを報告する。

## 機能要件
- manifestでid/版/説明/実行方式・相対実行先/必要ファイル/要求権限と現在の表示宣言を明示し、未知版/不正shapeは拒否する。Rustバイナリの対象OS/architectureを導入側が判別できる。
- 作成時に明示したファイルだけを配布物へ含め、配布物の検査で欠落/余剰・重複・内容破損を検出する。検証値をコードの安全性/作者の証明とは呼ばない。
- sourceの読取と配布物への書込は拡張コード/hookを実行しない。相対パスをsource根に限定し、実行先・補助ファイル・出力の種類/競合と有限性を検証する。
- CLIはJSONとして機械処理できるmetadata・結果を返し、エラーの終了コード/固定診断と失敗時に書き残す可能性を明示する。中断/期限/IO失敗を成功に変換しない。
- 導入は未提供と明記し、作成・検査だけで登録・承認・起動済みと主張しない。

## 非機能要件 / 制約
full/autonomous aidev。root実装/一次照合、別contextは内部文書/重要task/cross/fresh final点検。taskごとlocal commit、途中push/PR無し。元repo・固定参照・稼働環境・実state/資格情報不変更、隔離fixture/port/stateのみ。Nodeは通常JS拡張に維持し、作成/検査本体はRustとする。入力byte/ファイル件数/階層/個別と総量/IO予約を有限に保ち、encoded budgetとheap/PSSを同一視しない。大きければ要件・tasks時点でsliceを分ける。

## 完了条件（受け入れ基準）
- [x] AC1: 現在manifest/配布物を単一の厳密な形式として読み書きでき、metadata/要求権限/実行方式とnative対象環境を実行せず検査できる。
- [x] AC2: Rust/nativeとNodeの実例をともに可搬配布物へ作成・検査でき、現在Entry/権限/表示定義へ損失なく結線できる検証済み契約がある。SDK/登録/実行基盤の通常動作を壊さない。
- [x] AC3: 未知版、不正UTF8/JSON/重複/形・パス脱出/絶対パス/symlink/特殊ファイル、欠落/余剰/重複/破損と有限上限超過を成功にしない。
- [x] AC4: CLIから明示source/出力で配布物を作成し、検査結果をJSONで読める。任意hook/コード/依存解決を実行せず、秘密や無関係ファイルを暗黙収集しない。
- [x] AC5: IO失敗/競合/中断/期限で既存出力やsourceを破壊せず、受付/不明/完了・後処理を区別する。実IO/ファイル状態と負対照で所有・安全性を確認する。
- [x] AC6: scoped/static/実ファイル/実CLIと関連回帰・committed外部smoke、重要task/cross/最終独立reviewを通す。OS/未検証範囲を明記し、旧readerや初回移行処理を追加しない。
- [x] AC7: 作者の作成・検査手順/上限/形式/検証値の意味と制限を揃え、導入/有効化/業務services等を未完了のまま親へ同期して次workへ継続する。

## 未確定事項 / 確認したいこと
現在registration/persistence/CLIの適切な接点、manifest/bundleの有限形式・対象環境、source根に固定したIOと出力競合の保証をrootが調査・設計する。既承認方針内で自律判断し、範囲は作成/検査へ限定する。installを含めると保存/台帳/承認が別責務となるため次workへ分け、親T7を完了扱いしない。
