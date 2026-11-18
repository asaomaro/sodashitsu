# 検証記録

## T1 HTTP入出力

共通RustプロトコルはJSON有効27件、無効5件が通過した。三つのactionの必須項目、明示nullとCASの完全UUID、重複・余分・末尾・1KiB超、現行固定に限る対象workspaceと公開範囲を検証した。

## T2 実ペインと現在会話

会話・子・作業先スコープ関連のRustサーバー10件と実ブリッジ資格1件を通した。未報告・終了の証明、同じ親の再開と子イベントでの維持、別会話と終了からの再開での失効、明示停止と自然終了、新run、ログアウト、別サーバー、共通4枠、実ブリッジを確認した。証明を使った永続化はT3で結線する。

独立worktreeで親世代の検査を外すと、同じrunで親が開始した後に古い未報告の証明を拒否する試験が失敗した。ソースの復元と追跡ファイルのクリーン状態を確認した。[生出力](t2-negative-generation.log) [検証情報](t2-negative-generation.json)

## T3 状態文書と作業先

物理PJの検査、2つの競合するCAS、旧revision、読み取りでのファイル非作成、0600とハードリンク・異常文書の拒否、64件と最大長のJSON、確定前のPJ設定や実体・親会話・ログアウト、切断と確定後の期限、実処理の回収までの4枠を検証した。保存後のプロジェクト実体差し替えではboundを返さず、再照会でstaleを確認した。修正後の作業先関連の直接試験群は通過した。

独立worktreeで確定前と確定後の物理実体のチェックを別々に除くと、該当試験が失敗した。同じ実装のSHA-256へ復元した。[確定前](t3-negative-pre-commit-physical.log) [確定後](t3-negative-post-commit-physical.log) [検証情報](t3-negative-proof.json)

## T4 実HTTP

作業先固定に関係するRustサーバー12試験が通過した。実HTTPで匿名、形式、1KiB、対象の組、現在の親、古いrevision、認証済みの返答、キャッシュ制御、既存親報告、確定中の結果未確認コードを照合した。実ブリッジ資格が通常の作業先固定を内部から呼べないことも確認した。

## T5 設定と起動

デバッグ用の実Rustバイナリ、実PTY、実sodactlと通常HTTPの確認が成功した。既存のアプリ設定から別workspaceのPJを設定し、会話に固定、古いrevisionの書込拒否、正常再起動後に同じPJと会話を再確認、物理置換による失効、解除後の再起動でunboundを観測した。実terminal-clientブリッジは作業先のHTTPを404にした。シェルとPythonの構文検査を通した。

## 受け入れ照合

| 基準 | 検証内容 |
| --- | --- |
| AC1 | 実Rust CLIから親会話を報告し、実PTYのworkspaceとrunを通常ログインから指定。別workspaceのPJを固定、照会、解除。 |
| AC2 | 匿名と実ブリッジ、ログアウト、別runtime・別run・workspace/paneの不一致、外から会話IDやファイルパスを指定できないことを確認。応答に含める情報を状態ごとに照合。 |
| AC3 | 未報告と終了、別会話・旧run、物理PJの差替えと構成切替、同じ状態で再起動した後に同一会話を再報告する手順、解除後の再起動を照合。 |
| AC4 | 準備後の再確認、権限と実体の競合、CAS、切断・期限、確定結果と不明、上限、破損・リンク拒否、既定の他の操作を実行できる状態を検証。 |
| AC5 | 既存の親報告・作業参照・PTY、実ブリッジ、設定案内、負対照と外部配布用起動、最終独立レビューを照合する。 |

Linuxのローカル通常ログインを検証対象とした。実アカウントでのフック設定、Linux以外、リモート作業先、メモ・会話移送の機能は検証対象外。

## 失敗の証跡 — ディレクトリの再作成

隔離ディレクトリで64回作成と削除を繰り返し、63回で直前のinodeが再利用された。同一プロセスで即時に繰り返した場合は、inodeと作成時刻も62回一致した。カーネルの不透明なファイルハンドルを用いた別の試行では同じinodeの再作成にも異なる値が返った。Rustの回帰試験では、実プロジェクトを削除して作り直し、inodeが自然に再利用されなければ新実体のstat値を隔離した私用記録に設定して、比較として同じ条件を作った。以前の実装はboundを返した。[生出力](t6-negative-inode-reuse.log)

```text
matched device and inode using the replacement's actual values
test runtime::panes::hub::topology::tests::reports::binding_storage::recreated_project_loses_binding_even_when_the_filesystem_reuses_the_inode ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 631 filtered out; finished in 0.05s
```

対策前のコミット `ea202da` は外部隔離ビルドでRust743件と実起動2本が通過した。再作成の回帰試験で失敗するため、旧ビルドは最終受け入れに使わない。[旧ログ](external-work-binding.log) [検証情報](external-work-binding.json)

## T6 物理PJの再作成

ファイルハンドルを同じFDから照合する修正後、実PTYを用いる親報告・作業固定関連19件が通過した。開発時の対象試験を個別に実行した際は、実際に同じdevice/inodeが再利用され、staleになった。隔離worktreeの旧実装では、自然に再利用が起きなかったため置換先の実device/inodeを私用状態に入れて再現し、期待どおり失敗した。ファイル保存とプロジェクトファイルの既存試験100件も通過した。通常のファイル追加では同じプロジェクトとして固定を保つ。/procを指定した通常HTTPのset拒否・readのstale、対応領域の実ハンドル判定を確認した。[旧実装の隔離再現](t6-negative-real-inode.log) [復元情報](t6-negative-real-inode.json)

## 修正後の配布用起動確認

コミット `0a23ef4` を独立worktree、独立ビルド先、専用HOMEで `aidev smoke 20261118-native-work-binding` に通した。Rust745件（protocol27、CLI62、server656）と実起動2本がすべて成功した。38本の恒久起動設定をバイト単位で戻し、外部ツリーの追跡ファイルに変更がないことを確認した。別のファイルシステムや別OSでの実機検証は上位作業に残る。[生出力](external-work-binding-r2.log) [検証情報](external-work-binding-r2.json)

```text
native work binding smoke passed: real PTY and CLI, configured project, local authentication, durable revision and clear, physical replacement denial, normal restarts
smoke: pass (exit 0)
```

## T7 実際の入出力と終了

隔離worktreeで対象22件が通過した。保存が保留中でも別の実PTYへ送った入力が画面に出ることを観測した。実TCP切断は公開前に取り消し、実renameの競合では先に存在したファイルを保持した。書込みを確定後に止め、停止待ちの間は新しいサーバーが状態を取得できず、回収が終わると確定した記録で再起動できることを観測した。非対応試験は保存済みパスと現在のdevice/inodeを一致させた。非対応の照会判定と切断の検出を個別に無効にした隔離ビルドで、それぞれが期待どおり失敗した。[照会の負対照](t7-negative-unsupported-read.log) [切断の負対照](t7-negative-disconnect.log) [復元記録](t7-negative-proof.json)

## 最終の配布用起動確認

コミット `8f6ae34` の隔離worktreeと専用HOMEで `aidev smoke 20261118-native-work-binding` が成功した。Rust753件と実起動2本が通過し、作業先固定の実CLI・PTY・保存・通常再起動、ブリッジからの拒否を再確認した。38本の恒久起動設定は元のバイト列に戻した。[生出力](external-work-binding-r3.log) [検証情報](external-work-binding-r3.json)
