# 要件 · 開発Webアプリのプレビュー候補

## 背景と目的

親計画T8.15の遠隔Webプレビューを始める。利用者と開発エージェントは、アプリが動く実行先で、現在ペインの開発アプリを名前とローカルのportで登録し、候補の一覧・停止・削除を扱える。登録直後は候補を保持し、転送は次の表示許可・接続工程で扱う。

## ユーザーストーリー

- US1 · 開発エージェントとして、ペインの既存ソケット資格を使い、標準の `sodactl preview` から候補を管理したい。担当の起動中にアプリ名かportを変えて必要な候補を見分けられる。（AC1、AC2）
- US2 · ローカルや機器接続先を操作する利用者として、現在選んだペインの候補を読み書きし、runや機器が切り替わったときは、以前の資格と候補が新しい作業へ引き継がれない状態にしたい。（AC2、AC3）

## 範囲と固定入力

- TypeScript固定版 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/preview/PreviewService.ts::register/list/app/stop`、 `packages/protocol/src/preview.ts::PreviewMethods` と `PreviewApp`、 `packages/server/src/preview/PreviewService.test.ts:16–23` が候補、同名置換、状態と管理port拒否を定める。ユーザーとCLIの入口は `docs/remote-web-preview.md`、 `packages/cli/src/commands/preview.ts`、 `packages/server/src/surface/methods/preview.ts`。
- Rustの現在ペインと通常ログインの管理には `crates/protocol/src/pane_invocation.rs`、 `crates/server/src/runtime/pane_invocation.rs`、 `runtime/panes/hub.rs::invoke`、 `runtime/bridge/dispatch.rs` と既存の機器選択・WSを使う。実ペインと通常ログインのfixtureは `scripts/smoke_pane_invocation.py`、接続の交代は `scripts/smoke_agent_conversation.py::open_scope` に倣う。
- 通常ログインの利用者は、現行の認証済みWSに現在のworkspace・pane・runを指定し、登録・一覧・停止・削除を行える。機器接続先は現在選択したBの認証済みTerminalClientのscopeを通し、同じ対象指定と4操作をBで処理する。ペインソケットのCLIは自身の現在runの資格で同じ4操作を使い、他ペイン・機器を指定する引数は扱わない。停止・削除を確定する際は選択時の候補IDと世代を照合する。
- 候補の一意なIDと変更世代、名前、port、状態、所属workspace・pane・runを保持する。名前は前後の空白を落としたUTF-16の1〜80単位、同名は大文字小文字を含めて正規化後の文字列が一致する場合。portは1〜65535の整数。ポートは実行先のIPv4ループバックへ紐付く。登録は揮発性。viewer、helper、アプリの起動・配信、Vueの接続ビューは後続。旧設定の初回引継ぎを本体へ含めない。

## 受け入れ基準

- [ ] AC1: 現在の隔離PTYで、配布CLIの登録・一覧・停止・削除を実行する。最初の登録のUUIDと世代、同名の重複拒否、明示置換で同じIDと新しい世代、停止で停止状態と新しい世代、削除で対象が消えることを確認する。名前の空・80単位・81単位と大文字小文字を区別し、port 1・65535と0・65536、実行先の管理port、任意URLまたはホスト・コマンドを渡す形を判定する。実ループバックのアプリfixtureへ、登録と一覧だけではソケット接続が発生しない。
- [ ] AC2: 通常ログイン経由とペイン内の資格で、二つの実ペインを使う。同じ名前でも所属を区別し、別のペインの資格からは変更不可。1ペイン8件とサーバー32件の上限で新規のみ拒み、現在の登録は明示置換できる。同じrunで置換前の世代で停止・削除を要求し、新世代の登録が残ることを確認する。ペインを停止・再開して旧runの資格、続いて新runの資格で旧候補IDを使い、どちらも拒否する。削除またはサーバー再起動でも旧候補を復元せず、使えなくなった枠を現在runの別登録が使えることを確認する。
- [ ] AC3: Aと実OpenSSHで選択したBで、同じ名前を異なるportで登録する。Aの通常ログインとBの選択scopeで一覧を照合し、Bの候補だけを置換・停止してAのID、世代、port、状態が保たれることを観測する。切断前に使えた旧scopeでは以後の一覧と書込みを拒否する。新しいscopeからBの既存候補を読み、置換で新世代を取得する。通常ログインのペイン操作とペイン内の質問・表示の現行経路も通る。
