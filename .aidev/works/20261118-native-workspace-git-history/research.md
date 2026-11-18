# 調査 — プロジェクトごとの Git 履歴を安全に取得する

## 調査の問い

- 既存製品の履歴とプロジェクト範囲、および現行Gitの出力形式は何か。
- プロジェクトと.gitの物理位置を確認したまま、gitを固定範囲で実行できるか。
- 古いGitでも外部プログラム・通信を避け、実プロセスを期限内に回収できるか。

## 確認した事実

- Node版の `packages/server/src/workspace/WorkspaceTools.ts` のgit-logは `--all --graph --format=%H %s %d --decorate --no-color -n 150 -- .`。最大8秒・1MiB。サブフォルダ制限、作業中の差分とGit書込みを提供しない旨は旧版 `docs/workspace-tools.md`。Rustの履歴単位では、Gitのグラフ用表示を端末へそのまま渡す用途と、コミット関係として返す用途に分解できる。
- Gitの `log` は `--full-history` と `--parents` でpathspecに対応した親関係を選び、 `--topo-order` を利用できる。 `%H`、`%P`、`%s`、`%D` は完全ID、親、表題、装飾。 `%x00` で欄を区切る。 `--show-signature` は外部GPGを呼ぶオプション。[git-logの仕様](https://git-scm.com/docs/git-log)
- 隔離した通常Gitリポジトリで、 `--git-dir=. --bare` により.gitを実行時のcwdとして、 `--literal-pathspecs log --full-history --parents --topo-order --no-show-signature --no-patch --no-color --all -z --format=%H%x00%P%x00%s%x00%D -- nested` を実行した。未コミットのリポジトリは終了0で空。UTF-8タイトルを含むサブフォルダのコミットは4つのNUL終端項目で返り、別フォルダだけのコミットは出なかった。stdoutは有界に扱う必要がある。
- ホストの `/usr/bin/git` は2.43.0で、 `--no-lazy-fetch` はこの版にない。公式資料では環境 `GIT_NO_LAZY_FETCH=1` と同義で、 `GIT_OPTIONAL_LOCKS=0` は任意の書込ロックを禁止する。 `GIT_ALLOW_PROTOCOL` が設定されると、それ以外の通信方式は許可されない。隔離環境で空にした場合、明示の `-c protocol.file.allow=always` があってもfile transport開始前に拒否した。[Gitの環境](https://git-scm.com/docs/git)
- Rustの `runtime/files/inspection.rs::inspection_binding` と `with_inspection` は現行のCallerGrant、設定されたPJ、世代を境界に使う。 `runtime/panes/source.rs::workspace_version` と `file::ParentDir` が設定の変化、FDに結び付く実体、現在の名前を検査する。 `ParentDir::open_child` はリテラルの子をno-followで開く。 `StateFiles::pool` が有界Blocking IOを所有する。Git子の実行中にSource guardを保持する既存の口はない。
- Linuxの実Gitに、Rust std Commandのcurrent_dirで `/proc/self/fd/<dirfd>` を渡した。親が名前を移して元のパスに別ディレクトリを作成した場合でも、Gitは元のFDのディレクトリで動いた。名前が変化した場合は後段のFD再照合で拒否し、採用しない。
- `runtime/machines/ssh/process.rs` は実リーダーを未回収のままプロセスグループへ停止信号を送り、最後にreapする。SSH利用に固有の状態と認証は包まれているが、実プロセスを所有してから枠を返す順序は履歴にも必要。 `runtime/transport.rs::finish_services` はサービスが端末を塞がず停止し、状態leaseを返す前に所有を回収する。

## 設計への申し送り

- 通常のローカルな.gitディレクトリを前提として、最も近い祖先から取得する。実プロジェクトと.gitのFDを要求中だけ保持し、Git自身には.gitを固定cwdとして渡す。プロジェクトから見たliteral pathspecは、サーバー自身が検証した祖先との相対関係に限る。明示的なリンク、worktreeの.gitファイルや特殊なgitdirを別リポジトリへ暗黙解決しない。
- shellや親環境を使わず、依頼された操作を固定引数で指定する。外部diff、textconv、署名確認、pager、promisorのネットワーク取得を停止する。 `GIT_ALLOW_PROTOCOL` は古いGitを含めた禁止として使う。外部関連オプション、Git診断や未接続の情報を応答へ載せない。
- 履歴の提供ではコミット上限と親・参照・装飾の表現を明文化する。件数を知るためだけに全履歴を保持しない。実子の終了と票の回収、PJ変更/ログアウトの結果採用、消費されないパイプの扱いを独立して検証する。
