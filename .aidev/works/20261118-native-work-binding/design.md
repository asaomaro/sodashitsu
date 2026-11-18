# 設計 — 現在の会話に固定した作業先

LinuxのRustサーバーに、通常ログインから現在の会話の作業先を固定・照会・解除する操作を追加する。作業先は同じサーバー上で既にPJを設定したworkspaceとする。操作は戸別に明示し、他のworkspaceやローカルファイルへの切替を行わない。

## HTTPと現在性

- `POST /api/v1/work/binding` は `application/json` で `action`、`workspace_id`、`pane_id`、`run_id` を必須にする。actionは `read`、`set`、`clear`。setは加えて `target_workspace_id` と `expected_revision` が必要で、未設定に書くときはrevisionを明示的にnullとする。clearは完全な `expected_revision` を用いる。すべてのIDは小文字の完全なUUIDを受け付け、空UUIDを除く。未知・重複項目、余分なJSONとボディ1KiB超過を拒否する。HTTP応答をno-storeとし、最大1KiB。通常のセッションCookieを検査し、ブリッジはルートと内部入場の両方で拒否する。（AC1、AC2）
- Hubのジョブで、同じsource workspace/pane/run、PTY所有者の生存、停止要求、親報告を照合する。現在のrunが不成立なら旧run・停止中は409、未発見は404。エンジンと会話は現在の報告から取得する。setはClaudeまたはCodexの報告済み状態が必要。読取の状態は `unbound`、`awaiting_report`、`ended`、`stale`、`bound`。読み取りで保存値がなければunboundとし、保存値がある場合に親報告・PJを照合する。別会話、対象の消失、設定・実体不一致はstale。未報告と終了は別の状態。覚えているrevisionは現在runを検証した通常利用者へ返し、target_workspace_idはboundのときだけ返す。応答にはversion 1とsourceの3 IDを含める。clearは現在runと一致するrevを確認したうえで、古い会話の固定先の片付けにも使える。成功はunboundとする。（AC1、AC2、AC3）
- 全操作は停止・完了・owner channelの既存参照でrunの生存を確認し、現在の認証とsource/target PJを必要に応じて照合する。setは報告済み親会話とその世代も必要。readは未報告・終了も有効な観測として、取得時の報告状態と世代が返答まで維持されることを確認する。clearでは報告内容と世代を条件にせず、現在runと記録revisionを用いる。同じ親会話の再報告と子の開始・終了で親報告世代を変えない。カーネルID、会話ID、プロジェクトの絶対パス、保存ファイル名を応答や固定エラーへ含めない。（AC2、AC3、AC4）

## 永続化と採用

- Rustの状態ディレクトリに、同じサーバーleaseの下で専用の `work-bindings.json` 一つを保存する。新規v1はsource paneキーとsource workspace、報告エンジン・会話ID、target workspace、設定された絶対PJパス、実ディレクトリのdevice/inodeとカーネルのファイルハンドル、記録revisionを持つ最大64件の順序付き配列。状態ファイルは固定basenameと同じUID・非共有書込みを検査し、256KiBでは最大形を収容できないため最大1MiB、深さ8、2,048節点とする。重複pane・revision、不正なID・項目、通常ファイル以外を拒否する。存在しないファイルは空として扱う。読取は空状態ファイルを作らない。新規登録・解除時に構造から既に消えたペインを除く。停止しただけのペインの記録は維持する。通常再起動では再報告されたcurrent run・同じ会話・同じ物理PJを検証し、その後にboundを返す。（AC2、AC3、AC4）
- 取得したPJ設定・世代から、既存のworkspace-filesによる有界な実ディレクトリの検査を開始する。受付と成果の採用で同じターゲットを確認し、パス置換を検出する。FDに対して取得した不透明なファイルハンドルをdevice/inodeと併用し、inodeの再利用を区別する。ファイルハンドルを取得できないPJは新規固定を拒否し、既存固定の読取ではstaleとする。srcとtargetのPJ設定に実行中の世代が必要な処理は、既存のSourceスナップショットでまとめて確認する。Source guardやHub内で実I/O・awaitを行わない。既存のcurrent SourceやCallerGrantを互いに再入させない。（AC2、AC3、AC4）
- セッションと現在のscopeがチェックできた後に、専用の4枠（保有中もカウント）と1本の論理書込みを使う。運用の上限は1要求5秒。期限・切断で確定前に放棄した処理は採用しない。実I/Oが完了するまで枠を返さない。所有する確定の開始後は、強制中断や自動再送をせず実効果を確定する。保存の直前に、認証・run・前内容とexpected revisionを再検査し、setではさらに会話世代と対象PJの物理実体を確認し、 `PreparedWrite` でreplace/createを行う。成功時は実ファイルの再読取を照合する。採用前の拒否、保存できた効果、確定開始後に結論が得られない効果を区別する。確定中に停止やログアウトが発生し、既に検査済みの効果が確定した場合は保存結果を所有し、旧runや失効資格に状態を返信しない。次の正常認証によるreadで結果を確認できる。未知の効果が出たときは実ファイルの安全を確認するまで次の書込みを拒否する。権限やデータ取得に関わるバックグラウンドの巡回や定期起動は設けない。（AC2、AC3、AC4）
- 保存されたrevisionはリトライの結果確認のための値で、単独での権限を与えない。setとclearの同時要求は以前のrevisionを共用できず、一つを反映した後はその他が409になる。現在のPJが規定外・不明な場合も要求を別の対象へ向けない。通信・認証失敗時には操作を自動でやり直さない。（AC2、AC4）

## 依拠する既存の事実

現在runの判定と公式イベントの適用は `runtime/panes/hub.rs::Slot::active_run` と `State::invoke`、PTY所有者への停止と完了は `runtime/panes/owner.rs::Handle` を用いる。SourceのPJ世代を `runtime/panes/source/workspaces.rs::next`、既存の安定した物理PJを `crates/workspace-files/src/fs.rs::project` で確認できる。状態ディレクトリの所有権と実効果は `runtime/storage.rs::StateFiles`、`crates/persist/src/atomic.rs::PreparedWrite::commit_with_check` を利用する。旧版と対応する起点は [調査](research.md) を参照。

## 検証

- AC1: 専用の実PTYから親の公式JSONをCLIに与え、通常ログインで別workspaceへ固定し、readで照合しclearで解除する。
- AC2: 通常Cookie無し・入場後logout・実ブリッジ・別runやworkspace/pane不一致・偽の会話やパス・余分な入力を拒否する。現在source/targetが証明できない際の本文やエラーに敏感な値を含めない。
- AC3: PJ設定変更とパスの実体差し替えを別々に試す。未報告、終了、別会話、同じ会話、新run、旧run、削除、同じ状態ディレクトリの通常再起動、解除後の再起動を確認する。
- AC4: 確定直前の実保存で故意に待たせ、認証失効、会話変更、PJ世代変更、同時書込み、期限・切断、保存の失敗を観測する。拒否と既に進んだ効果を区別し、readで実際の状態を確認する。上限、無操作時、他PTYの通信、所有するI/Oの回収も確認する。
- AC5: 親報告・元の作業参照・PTY操作の回帰を確認し、利用手順を記す。専用環境で実バイナリとCLI・実HTTP、保存の負対照、独立最終レビューを検証する。

遠隔サーバーへのbinding、メモ、Vue/TUI/CLIの操作、本文の転送と作業の実行は上位計画の後続範囲。
