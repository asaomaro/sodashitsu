# タスク · 現在のプロジェクトのGit履歴と変更を見比べる

## 実装方針

[要件](requirements.md)と[設計](design.md)を一つのworkで実装する。現行Git APIの読取りを両クライアントにつなぎ、現在のPJで一覧から差分へ進み通常端末へ戻れることを、配布物で一緒に確認する。各タスクで範囲を絞って検証し、ローカルコミットする。

## 作業順序と依存関係

下の `依存:` に従う。APIへの接続を用意した後、Webと端末版をそれぞれ通常の画面から操作できるようにする。実Gitと配布物で両方の操作を確認して結合の受入とする。

## リスクと留意点

- 認証と現在のPJの固定は既存サーバーが要求ごとに担う。利用者の選択、接続、画面の世代、構成が変わった後に受け取った結果は各画面の採用前に確認する。作業ツリー差分の応答には要求パスが入らないため、元の要求との対応も画面側で保持する。
- 既存ファイル編集が持つ未保存の入力と、Git閲覧の選択や結果を独立して扱う。端末版は閲覧前後の描画と入力を切り替える間も、今の管理接続を処理する。
- T1〜T3は応答検査、対象の固定、入力所有をそれぞれ独立点検する。T4の試験・文書・スモーク登録はwork全体の横断点検に含める。結合試験で現在のrun確認の不具合が見つかったため、T4の採用・フォーカスの権限境界修正にも独立taskcheckを掛ける。

## テスト方針

- タスク内で変更に関係する型検査・単体または対象を絞った結合試験を実行する。配布物全体の確認はT4でまとめ、現行サーバーのGit読取りのスモークと追加した画面のスモークを、作業フォルダ外の固定候補で確認する。既に同じ候補で実行した全体テストを繰り返さない。変更や統合によって検証対象が変わった場合は該当範囲を再確認する。 [既存のGitスモーク](../../../scripts/smoke#L520)
- Webの合否は実ChromiumのDOM、フォーカス、要求、通信を使って判定する。通常端末版は実TTYに描画された表示と入力先の実PTYで判定する。試験用の別接続は設定とサーバー状態の確認に使う。遅延応答の破棄を取り除いた対照で該当する検証が失敗することを一度確認する。不具合修正の回帰試験には規約の負の対照を適用する。 [ブラウザー観測](../../conventions/e2e-observe-browser.md) [回帰試験の対照](../../conventions/regression-negative-control.md)

## タスク

- [x] T1: 現行Gitの四つの読取りをWebクライアントと端末版の接続に加える。
      対象: `web/src/client.ts:1858` とGit応答を読む新規モジュール、`crates/tui/src/connection.rs:444` とGit読取りの新規モジュール、`crates/protocol/src/git_history.rs`・`git_diff.rs` と `crates/workspace-files/src/git_worktree.rs` の現行型。根拠 research A1〜A3。
      依存: なし
      AC: AC1, AC2, AC3
      点検: Git経路に限定した応答上限、期限と取消、既存認証、正しいHTTP状態・型・workspace・コミットID・モード、異なる要求の応答、未追跡と空の状態の検査を確認する。Rustの `History`・`Changes` の非公開フィールドには、検証済みの `to_value` か必要な情報だけを返す読取りアクセサーを使う。アクセサーを追加したときは公開型の変更も点検する。HTTPハンドラーと既存の応答形式は変更しない。
- [x] T2: 配布Vueの通常画面に、履歴・変更一覧・差分のGit閲覧を結線する。
      対象: `web/src/components/WorkspaceSession.vue:361` の画面管理と同ファイル `focusUI`、`web/src/client.ts:2338` の構成再読込み、Git閲覧の新規コンポーネント。根拠 research A1、F4〜F5。
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      点検: 現在のPJと対象世代、履歴と変更の選択、別々の同名行、狭い画面、既存ファイルの未保存確認、フォーカスと端末入力、閉鎖・接続交代後の遅延応答を確認する。
- [x] T3: Linux通常端末版に、同じGit閲覧と元の端末への復帰を結線する。
      対象: `crates/tui/src/input.rs:429` のprefix操作、`crates/tui/src/view/tab.rs:1035`・`:1546` の描画休止と復帰、`crates/tui/src/connection/tab.rs:355`・`:974` の通常管理構成、Git閲覧の新規表示。根拠 research A2、F4〜F5。
      依存: T1
      AC: AC1, AC2, AC3, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      点検: 実行を継続しているタブで取得中の管理接続を処理し、対象変更後に旧結果を出さない。キーと貼り付けの隔離、現行描画と確認後の通常入力、run交代後の入力先を確認する。
- [x] T4: 配布物のWebと端末版を実Gitで検証できるようにし、使い方を記録する。
      対象: `web/src/client.ts`・`web/src/components/WorkspaceSession.vue`・`WorkspaceGit.vue`、`crates/tui/src/connection/git.rs`・`crates/tui/src/view/tab/git.rs` の結合時に発見した現在のrun照合修正、`scripts/smoke`・`.aidev/config.yml`、`scripts/smoke_git_history.py` と `scripts/smoke_terminal_schedules.py` の隔離起動・TTY手順、新規ChromiumとTTY試験、`docs/workspace-git.md`・`docs/tui.md`。根拠 research A4。
      依存: T2, T3
      AC: AC1, AC2, AC3, AC4, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      点検: 分岐・マージ、限定PJ、両モードと未追跡、同名二行、既存編集の取消、狭幅Webの一覧・差分・閉鎖、遅延・切断を配布候補で観測する。閲覧中のキーと貼り付けが実PTYに届かず、元のrunを継続するときは復帰後の入力が同じ実PTYに届くことを確認する。元のrunが交代した場合は既存の再選択後に現在のrunへ入力が届くことを確認する。Gitのindex・参照・作業ファイルを前後で比較し、起動と検証の入口をスモークに登録する。
