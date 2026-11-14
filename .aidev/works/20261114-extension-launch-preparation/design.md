# 仕様: 拡張の起動準備

## 概要 / 設計方針
stdのみのlaunch moduleを既存transportの手前へ置く。承認済み設定を受け取る将来controllerから使う純粋adapterとし、準備でプログラムを実行しない。型付きnative/JSと既存raw shellの入口を分け、legacy commandを自動解析しない。

## 対象範囲
crates/extension-host/src/launch.rs、launch tests、fixtures/extensions/launch-environment.jsonと生成script、launch用実process smokeと利用文書。process feature未選択時も環境/Node探索を使え、Tokio依存を増やさない。

## 依拠する既存の事実
research F1–F5および各実装アンカーを参照。環境規則は旧extensionLaunch.ts/buildExtensionEnvとpaneEnv.ts/PANE_ENV_DROPPED。URLはExtensionHost.ts:1030–1032。旧user登録のprocess.execPathはpluginPackage.ts:357–359。LaunchSpec型は既存process/mod.rs。原本hashはfixtures/extensions/launch-environment.json。

## インターフェース / データ構造
- Environment = BTreeMap<OsString,OsString>。Context: id:String, scope:Scope::{User,Project}, root:Option<PathBuf>, run_id:String, server_url:Option<OsString>。
- build_environment(base:&Environment, context:&Context)->Result<Environment,PrepareError>。
- resolve_node(configured:Option<&Path>, env:&Environment, scope:Scope, cwd:&Path)->Result<PathBuf,PrepareError>。
- feature process下のprepare_native(program,args,cwd,base,context)、prepare_javascript(script,args,cwd,base,context,configured_node)、prepare_legacy(command,cwd,base,context)はLaunchSpecを返す。

## 振る舞いの詳細
1. Linux外はUnsupportedPlatform。baseをclone/filterして管理17キーを完全一致除去。projectのみPATH絶対要素を順のまま残し、全て落ちれば/usr/local/bin:/usr/bin:/bin。PATH欠如なら追加しない。user PATHは未改変。
2. id/scope/run_id追加、project && rootありの場合だけroot追加。server_urlはSomeかつ非空だけ追加。値/引数はOsStringで保持。全APIはグローバルenvを変えず、自動ログを出さない。
3. Node明示指定は絶対パスを要求し、不正ならエラーで終了。候補はcanonicalize、regular file、実行bitの有無を確認。/proc/self/exeとdev/inodeが同じなら自己実行として拒否（hardlinkも含む）。候補を実行しないためNode実体/versionは保証しない。
4. 未指定時はPATH順にnodeを探索。projectは同じPATH安全化を内部でも行う。userの相対/空要素は明示cwd基準。cwdは絶対を要求。不正候補はskipし有効候補を返す。PATH無し/全候補無効はNodeNotFound。
5. native/JSのprogramまたはscript/cwdは絶対。JSは解決Nodeをprogramにしてscript,argsをそのままargvに置く。legacyは/bin/sh -cとraw commandのまま。空/NUL等のOS起動エラーは既存spawnが返す。prepareは承認を代行しない。

## ドメイン固有の考慮
run_idは呼出側UUID生成責任。拡張config idは記述名であり実体UUIDとは異なる。API_KEY等任意の利用者変数は旧仕様通り維持するため、一般的な秘密情報の全除去を約束しない。PATH/file置換のTOCTOU、意図した外部プログラムの安全性は承認とインストール境界の責任。

## エラー処理 / 異常系
UnsupportedPlatform、AbsolutePathRequired、InvalidNode、NodeIsSelf、NodeNotFound、SelfIdentityUnavailable。エラーは固定説明を返しenvやcredential値を含めない。明示候補不正時にfallbackしない。

## 受け入れ基準との対応
- AC1: 入力は旧builder直接実行72ケース（fixture/hash/生成script、research F5）。Rust envと比較する。
- AC2: 入力はfixtureの旧/現在URL、Rustテストの非UTF8 env/PATHとbase clone。出力一致とbase不変を確認する。
- AC3: 入力はテスト専用temp treeの実行bit違い/相対PATH/順序/自己symlink/hardlink。実行されたらmarkerを残す候補を作り、探索後marker無しを確認する。
- AC4: 入力は既存native fixtureのenv確認mode、新Node fixture、合成legacy shell command、明示cwdと合成base。準備specを既存transportへ渡しenv/argv/NDJSONを確認する。
- AC5: 入力は変更workspaceのfmt/clippy/all features tests/build、外部worktree snapshotとsmoke、生の実行ログ、独立点検とfinal review。未対応/未検証をREADMEとtest-resultへ記録する。

## 複雑度 / architecture判定
新状態管理や永続化、別サービス、既存上位境界変更は無い。既存process前の単一同期準備moduleなので追加architecture工程は省略する。
