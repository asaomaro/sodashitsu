# 作業計画 — 拡張から操作元への起動依頼

- [x] T1: 拡張と通常画面が使う現在の型を定義する。
  対象: `crates/tasks/src/extension_operator.rs` とその公開・単体試験。
  依存: なし
  AC: AC1, AC3, AC4
  点検: 厳密入力、kindと相対名、状態とfailure、ページと上限。
  検証: 未知欄・不正資格文字列・未知kind・過大・応答相関・秘密の出力を確かめる。
- [x] T2: 受付と保持した指示ファイルを既存のタスク所有者へ接続する。
  対象: `crates/server/src/runtime/tasks/{mod,targets,prepare,operator}.rs` と関係する拡張Control、実行世代の試験。
  依存: T1
  AC: AC1, AC2, AC4, AC5
  点検: 共有容量、生成世代、物理PJ、安定ファイル、失効と所有権。
  検証: 非実行の準備、同一性、別owner、アプリ移動、PJ差し替え、取消、期限、停止。
- [x] T3: 通常ログインで依頼の閲覧と拒否を行う。
  対象: `crates/server/src/runtime/http/work` の専用経路と `tasks/operator` の照合、実HTTP/WS試験。
  依存: T2
  AC: AC2, AC3, AC4, AC5
  点検: 現在のログインと接続、物理PJ、ページと公開内容、拒否と並行。
  検証: 通常Cookie、実WSを持つ拒否、別接続、現在スコープ、ページ、拒否で起動しないこと。
- [x] T4: Rust・Node SDKと実拡張の例を接続する。
  対象: `crates/extension-sdk`、`packages/extension-sdk`、実プロセス fixture。
  依存: T1, T2, T3
  AC: AC1, AC2, AC3, AC5
  点検: 両SDKの同じ契約、メソッド、結果相関と再要求。
  検証: 実Rust、実Node、現在のアプリを使って受理・拒否・追跡。権限の無い例を拒む。
- [x] T5: 配布と実環境で確認し、後続の結線境界を公開する。
  対象: `scripts/smoke`、`docs/extension-tasks.md`、受け入れの記録。
  依存: T1, T2, T3, T4
  AC: AC1, AC2, AC3, AC4, AC5
  点検: 全体点検にまとめる。
  検証: 隔離配布で通常接続・SDK・実プロセスと終了、負対照、独立最終レビュー。

- [x] T6: 実拡張の公開タスク操作の集合を既存の権限試験に反映する。
  対象: crates/server/src/runtime/tasks/hub_tests.rs。
  依存: T4, T5
  AC: AC1, AC4, AC5
  点検: テストのみ。独立最終レビューに含める。
  検証: 許可された全8名と、無資格・未接続・停止後に公開されないことを照合し、隔離配布を再実行する。

- [x] T7: 準備の終端、同一依頼、公開の物理失効と対象OSを修正する。
  対象: runtime/tasks/operator.rs と関連の実行・HTTP試験。
  依存: T6
  AC: AC1, AC2, AC3, AC4, AC5
  点検: Source公開競合、同一依頼の順序、物理差し替え、通常HTTPの現行性とLinux限定入口。
  検証: 競合中の準備終了、両ID順、差し替えからの復元、失効した本文の回収。
- [x] T8: プロジェクト読取りを状態保存と独立した有限枠に移す。
  対象: runtime/tasks/mod.rs、operator.rs、owner.rs、関連試験。
  依存: T7
  AC: AC2, AC4, AC5
  点検: IOの容量、終了、通常ログインとプロジェクト読取りの隔離。
  検証: 二件のプロジェクト読取りを待機させ、通常の状態保存・認証が通ることと読取りが終了することを確認する。

- [x] T9: ディレクトリの誤置換と読み取り期限の失効を確定する。
  対象: runtime/tasks/operator.rs、workspace-filesのPJを開く境界、関連試験。
  依存: T7, T8
  AC: AC2, AC3, AC4, AC5
  点検: ENOTDIR・リンクループの分類、5秒の期限、所有中の枠と状態リース。
  検証: 通常ファイルやリンクループへ置換して復元しても旧依頼を使えず、止めたI/O中に期限結果を返し枠を維持する。

- [x] T10: 読めなくなった既存PJと新規受付時の物理競合を扱う。
  対象: runtime/tasks/operator.rs、関連APIの試験と既存拡張の利用手順。
  依存: T7, T8, T9
  AC: AC1, AC2, AC3, AC4, AC5
  点検: 物理照合不能を観測した記録の失効、旧保留と新規の一件性、期限や枠だけが不足したときの結果。
  検証: EACCESの置換と復元、別の有効PJへの置換直後の新規受付、現行プロジェクトでは競合を維持する。

- [x] T11: 既存のIO停止試験で実workerがブロックに入ったことを観測する。
  対象: crates/tasks/src/io/tests.rs。
  依存: T10
  AC: AC4, AC5
  点検: テストのみ。独立最終レビューに含める。
  検証: 実workerが停止要求の後も残り、最初の待機者の取消後に別の待機者が終了を確認する。

- [x] T12: 確定した物理失効を対象の依頼に固定し、一覧の候補と設定をそろえる。
  対象: runtime/tasks/operator.rs・関連試験と必要な試験の同期。
  依存: T7, T9, T10, T11
  AC: AC1, AC2, AC3, AC4, AC5
  点検: 照合結果の固定、現在の通常資格、物理失効の単調性、ロック順、別PJの観測。
  検証: 失効を確定した直後にSourceを公開中にして元の物理PJを復元する。旧設定を読んだ一覧と新PJの依頼を競合させ、正しい依頼が使えることを確認する。
