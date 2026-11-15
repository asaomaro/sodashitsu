# 仕様: native session domain

## 方針 / 対象
旧Value/Zod/JS readerを削除し、current typed serdeモデルへ直接置換。対象はdomain crate、旧session比較基盤、smoke/config/docs/親T1。core状態だけの純粋libraryで、I/O/起動/サービス固有情報は実装しない。未知データを透過保持するValue/extra mapも作らない。

## 依拠する既存の事実
research A1–A5。旧readerはlib.rs/schema.rs/scalars.rs、consumerはtests/session.rsとexamples/session_smoke.rsとscripts/docsだけ。uuid/getrandomとproduction auth smokeを再利用できる。現行native domainの実装はまだ無く、このworkで定義する。

## API / 型
- `new_id() -> Result<Uuid>`: getrandomで16bytesを生成しUuid Builderでv4化。失敗はEntropy。
- `Snapshot {saved_ms:u64, workspaces:Vec<Workspace>, groups:Vec<Group>, focus:Option<Focus>}`。
- `Workspace {id:Uuid,label:String,cwd:String,group_id:Option<Uuid>,active_tab_id:Uuid,tabs:Vec<Tab>}`。
- `Tab {id:Uuid,label:String,focused_pane_id:Uuid,zoomed_pane_id:Option<Uuid>,layout:Layout,panes:Vec<Pane>}`。
- `Pane {id:Uuid,label:Option<String>,cwd:String,shell:String}`。
- `Group {id:Uuid,label:String,collapsed:bool}`、`Focus {workspace_id:Uuid,tab_id:Uuid,pane_id:Uuid}`。
- `Layout`: internally tagged `kind`、`Pane {pane_id:Uuid}` または `Split {id:Uuid,direction:Direction,ratio:f64,first:Box<Layout>,second:Box<Layout>}`。Direction right/down。split ratioはfiniteかつ0<ratio<1。
- `SessionDocument::new(Snapshot)->Result<Self>` / `empty(saved_ms:u64)->Self` / `parse(&[u8])->Result<Self>` / `snapshot()->&Snapshot` / `into_snapshot()->Snapshot` / `to_json()->Result<Vec<u8>>`。
- `Workspace::single(cwd:String,shell:String)->Result<Self>`: UUID workspace/tab/paneを別々に生成、label空、zoom/group/labelはNone、layout単一pane、選択を同paneへ設定する。
- public構築型はSerialize/Deserialize/Clone/Debug/PartialEq。SessionDocumentの中身はprivate、不変参照だけを公開し、new/parseで検証する。

## wire / エラー
wire rootは`{schema_version:1,snapshot:Snapshot}`。全field必須、Option fieldもmissingは拒否しnullだけをcurrent値として許す（required deserialize hook）。全object/enumでdeny_unknown_fields、重複field/unknown enum拒否。schema_versionはu16で1だけ。旧field名/alias/デフォルト/形式判別なし。日時は整数、通常UTF8/JSON、数値のJS正規化なし。

ErrorはInvalidJson/InvalidSession/LimitExceeded/Entropyの固定値で入力を含めない。parseは4MiB/JSON入れ子48を先に検査してからtyped deserialize、semantic validateを実行。元の入力量・depth検査は通常の境界として保持。to_jsonも4MiB上限。純粋libraryはファイル・shell・認可操作を行わない。

## 不変条件 / 上限
実体ID（group/workspace/tab/pane/split）はnil禁止・文書全体で一意、参照IDは同じ対象を使う。全実体8192件以下、文字列は各16KiB以下・NUL禁止、cwd/shellは非空。workspaceのtabsとtabのpanesは非空。layout深さ16以下、葉は各pane一回ずつでpane集合と完全一致、split idも全体ID集合へ登録。focused/zoomはそのtab内、active tabはそのworkspace内、group参照は実在group。

global focusはnullか実在workspaceのactive tabかつfocused paneと一致。空snapshotはgroups/workspaces空・focus nullで有効。UUIDを読取り時に再生成しない。Snapshotを直接組み立てた場合もnewが全条件を検証する。深過ぎるlayoutは再帰前に拒否する。

## 検証入力 / 導線
testsはWorkspace::singleと手製typed snapshotから分割・複数workspace/group/focusを作りroundtrip。JSON mutationで不明version/項目/重複key/型/Option欠落、typed mutationで重複/nil/切れた参照/比率/配置/上限を検証する。旧oracleは削除し一致試験をしない。release session_smokeはmemoryのみで新規作成→分割/group/focus→保存/reparseと不正拒否、明示path不要。scripts --sessionをproduction exampleへ変更し、authとともにsmokeCommandsへ登録する。

## AC対応
- AC1: single/empty/手製typed複合snapshotをnew→to_json→parseし全体とIDを比較、新規UUIDのversion/一意性を確認。
- AC2: 上記JSON/typed mutationと入力bytes/depth/text/entities/layout限界を正負試験。snapshotの可変公開/IOがないことを点検。
- AC3: research A1–A3の全consumerを直接置換/削除し旧symbol/参照/専用toolsの不在audit。
- AC4: scoped tests/fmt/clippy/workspace check、auth+domain releaseのcommitted外部smoke、taskcheck/cross/fresh final/local task commits。親T1完了と残るT2/T3を記録し継続。

## 構造評価
単一の純粋crate内でwire/型/validationへ責務を分ける。複数runtime component・新規サービス依存・複雑なプロセス所有の変更は無いためarchitecture工程は追加しない。既存native authへの依存も無い。
