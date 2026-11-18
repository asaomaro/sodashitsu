# 統合テスト — Linux の別マシン接続

## 子テストから引き継いだ範囲

| 子 | 受入済みの範囲 | 親で照合する経路 |
| --- | --- | --- |
| [01-core](01-core/test-result.md) | 登録・操作台帳・制限付きワイヤー | 実保存、OpenSSH、B の認証と稼働状態 |
| [02-bridge](02-bridge/test-result.md) | OS 資格と接続専用認証、サーバー本体への中継、通常の再起動 | A の SSH と B のブリッジをつないだ利用と終了 |
| [03-ssh](03-ssh/test-result.md) | SSH 子の所有、台帳の保存と結果、現行の接続状態 | 認証済みの HTTP/WS、CLI と Vue の管理 |
| [04-proxy](04-proxy/test-result.md) | 認証と接続世代を照合する中継、CLI、有限の状態通知 | ブラウザー上の切替・明示操作と B 端末の入力 |
| [05-ui](05-ui/test-result.md) | 現行接続先の維持、管理と切替、読み取り、端末とフォーカス | 独立した同一コミットの 3 入口で全経路を照合 |

## 受け入れ基準と実行箇所

| 基準 | 検証 |
| --- | --- |
| AC1 | strict registry の試験、実 CLI の登録・名前変更・更新・無効化・削除、A の通常再起動と同じ登録 ID。保存は現在形式に限り、SSH の鍵やログイン資格を台帳に入れない。 |
| AC2 | 実 OpenSSH、試験用公開鍵と pinned host key、B のブリッジと現在の実サーバーの Hello/往復。未知ホスト鍵、B の旧起動 ID、受信破損、EOF、切断後の再接続を区別する。 |
| AC3 | 実 Unix ソケットとカーネル資格の確認、HTTP の Cookie/Host/Origin、別ログインからの scope 拒否、片方のログアウト後も別利用者の WS が継続することを確認する。 |
| AC4 | A と B が同じワークスペース UUID を持つ fixture で照合する。旧物理接続の要求と他 realm の端末入力を拒否し、遅い旧読み取り結果を現在の表示へ採用しない。 |
| AC5 | 同じコミットの実 A/B サーバーを CLI とブラウザーから操作する。B の workspace、端末の表示・入力・リサイズ、読み取り、A の通常端末と再接続を確認する。 |
| AC6 | 子の wire・mux・所有テスト、独立実行の全 server lib、遅い IO・大きい正常 WS 状態・子の寿命を確認する。未選択状態は摘要だけを通知し、監視のない状態で出力を複製しない。 |
| AC7 | A で停止、無効化、削除、切断を行い、B の実行 ID を保つ。B の通常再起動で旧 realm を拒否し、新しい相手に対する明示的な選択を確認する。 |
| AC8 | 認証・接続元機器・接続世代・相手のサーバー起動を結び付ける。実 API と Vue が対応する読み取りに限定し、操作委譲や追加ビューなどの権限を広告しない。 |
| AC9 | 子の負対照はそれぞれの記録で実 build・指定 failure・SHA 復元を照合。子の独立レビュー後、親の 3 入口を同一コミットで再実行し、横断点検と独立レビューを行う。 |
| AC10 | 利用手順と実装案内に、現行の使い方、境界、未検証 OS と資源比較を記載する。 |
| AC-I1 | 一覧から管理・選択へ入り、理由の表示、close/Escape、起点へ戻る動作を実ブラウザーで確認。 |
| AC-I2 | 名前付きの対象確認、古い revision の拒否、応答を失った既知 ID の手動照会、ドラフトの保全、無効化と復帰の選択、再送抑止を確認。 |
| AC-I3 | ブラウザーの native Tab/Shift+Tab/Enter/Space/Escape、IME、既存端末のコピー・貼付を確認。 |
| AC-I4 | 起点が消えた場合の復帰、遅い応答が別のダイアログを閉じないこと、期限切れ操作の追跡終了後のフォーカスを確認。 |
| AC-I5 | 管理・切替中の入力漏れを防ぎ、同一実行主体での接続復旧では端末 DOM を維持し、新しい B プロセスは選び直す。 |

## 検証環境の限界

試験は Linux の同一 OS ユーザー内で、隔離 HOME・設定・鍵・state・port・PTY を使った。実 Unix ピア UID が期待値と違う場合の拒否は試験済み。別の OS アカウントで起動した実プロセス、Linux 以外の実機、正式なメモリーと CPU の比較は別工程に残る。上位の作業先固定、操作委譲、リモートデスクトップ等は後続の実装を待つ。子で閉じた過去の不具合は各子の再検証に残し、親の新しい合格件数へ重ねて加算しない。

## 統合起動確認 R1 の失敗

独立 worktree の `244e88c` で `--machine-bridge` の前半49件は成功。server lib 606件のうち605件が通過し、実 OpenSSH の fixture 終了が1件失敗した。SSH と Web の後続コマンドには進んでいない。証跡は `external-joint.json` と `external-joint.log`。

```text
runtime::machines::ssh::tests::private_real_openssh_auth_fixed_command_fragmented_hello_and_both_sequences_continue --- FAILED
....................................................................................... 567/606
.......................................
failures:

---- runtime::machines::ssh::tests::private_real_openssh_auth_fixed_command_fragmented_hello_and_both_sequences_continue stdout ----

thread 'runtime::machines::ssh::tests::private_real_openssh_auth_fixed_command_fragmented_hello_and_both_sequences_continue' (373266) panicked at crates/server/src/runtime/machines/ssh/tests.rs:132:9:
private SSH contract fixture failed


failures:
    runtime::machines::ssh::tests::private_real_openssh_auth_fixed_command_fragmented_hello_and_both_sequences_continue

test result: FAILED. 605 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 117.22s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
smoke: fail (exit 101, 3 本)
```

テストは3番目の応答を受信した後、試験用相手が終了ステータスを送信し終える前でも SSH 子を停止できる。03-ssh で正常終了の観測を同期する。親横断点検の4件は 04-proxy と 05-ui へ差し戻す。

## 統合起動確認 R2 の成功

コミット `aacadc61317aa0c0e8c8160e9be81958a8058f2f` の隔離 worktree、独立 target と HOME で、恒久の `--machine-bridge`、`--machine-ssh`、`--machine-web` を同じ製品から実行した。結果は Rust 680 件、対象 Vue 136 件、Chromium 5 件、プロセス起動確認3本の計824件、失敗0件。先に確認した全 Vue 508 件には対象136件を含むので、ここでは重ねて加算しない。

- bridge は実サーバー2プロセス、正例3・拒否7の stdio/Unix 経路。長い Unicode パス、カーネル資格、EOF、B の旧資格拒否、再起動後の UUID と接続切断後の PTY を確認した。
- SSH/CLI は独立した CLI 契約試験と実 OpenSSH / Rust A/B の試験。認証済み6リンク、未知ホスト鍵拒否、A の終了と実 SSH 子の回収、B の実 PTY 継続、A の同じ登録 ID、同 UUID の別マシン隔離、物理回線を指定しない WS と不一致を拒否することを確認した。
- Chromium は実 SSH 経由の A/B 管理・切替・端末・読み取り1件、ローカル端末3件、表示設定1件。A/B では再接続前の実物理 ID の拒否、現行回線での入力と resize、異なる B プロセスへの明示再選択、503・502・矛盾する409の表示と再送抑止、実 B の明示作成を確認した。
- 配信 JS/CSS は分離した Vue ビルドと同じバイト。起動確認設定は34本、SHA-256 `fa00aa6429bfc46888c95301b6017b393ce4dd446b0d3849c14e2e52308692a0` へ復元し、独立 worktree の追跡ファイルに差分なし。全生出力と集計は `external-joint-r2.log`、`external-joint-r2.json`。
- 統合の第一回で失敗した OpenSSH fixture の終結同期、親横断で見つけた HTTP の確定結果の範囲と WebSocket の接続世代は担当子で修正・再レビュー済み。Linux 同一 UID 内の検証という範囲は維持する。

## 親最終 R1 修正後の統合再確認 R3

- 停止時に対象変更が中継に入る前の応答を固定した。送信後に正規の成功を確認できない場合は結果不明を保持する。対象の終了条件、重複キー、成功のステータスと本文は子の回帰試験と修正前の負対照で照合した。
- 独立環境の `--machine-bridge` と `--machine-ssh` は `94cb695` で通過した。この版には最終レビュー後の Rust 修正を含む。Rust は681件、ブリッジ・CLI・実OpenSSHの起動確認3本、失敗0。後続のVue修正の前後で Rust、Cargo のマニフェストとロック、両起動確認スクリプトと CLI 試験スクリプトに差分がないことを `git diff --quiet` で照合した。Rust の全体試験は重ねて実行せず、最新の配信資材で `--machine-web` を別実行する。生出力は `external-backend-r3.log` と `external-backend-r3.json`。
- 最新コミット `dbc3aa8` の独立 `--machine-web` は対象Vue136件とChromium5件が通過。実Bの起動・入力・サイズ変更・停止の回収条件・明示再起動を確認し、201で本文が壊れた場合も結果不明を表示した。配信 JS/CSS とビルドは一致。全Vue509件は別に実行し、対象136件と重ねて加算しない。生出力は `external-joint-web-r3.log` と `external-joint-web-r3.json`。
- R3 合計は Rust681、対象Vue136、Chromium5、起動確認3本で825件、失敗0。両実行の後で34本の起動設定の SHA-256 `fa00aa6429bfc46888c95301b6017b393ce4dd446b0d3849c14e2e52308692a0` を復元し、隔離 worktree の追跡ファイルは差分なし。
