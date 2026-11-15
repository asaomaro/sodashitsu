# Rust版の保存セッション

`sodashitsu-domain`は新規利用向けの純粋なcoreモデルです。workspace/tab/pane/分割/グループ/選択を、型付きの単一保存形式で扱います。ファイル保存とプロセス復元は後続serverの責務です。

```rust
use sodashitsu_domain::{SessionDocument, Snapshot, Workspace};
let workspace = Workspace::single("/tmp/project".into(), "sh".into())?;
let snapshot = Snapshot {
    saved_ms: 0,
    workspaces: vec![workspace],
    groups: vec![],
    focus: None,
};
let document = SessionDocument::new(snapshot)?;
let restored = SessionDocument::parse(&document.to_json()?)?;
assert_eq!(restored, document);
# Ok::<(), sodashitsu_domain::Error>(())
```

`Snapshot`等は構築用の未検証データです。`SessionDocument::new`と`parse`が検証し、documentは不変参照` snapshot()`か所有を取り出す`into_snapshot()`だけを提供します。編集後は再び`new`で検証します。`empty(saved_ms)`は空の新規状態を作ります。

wire rootは`schema_version: 1`と`snapshot`。全項目を必須とし、`focus`、`group_id`、`zoomed_pane_id`、paneの`label`はnullを許します。欠落、未知項目、不明version、重複key、不正型は拒否します。日時はu64整数のepoch msです。旧Node形式の読取・自動救済・移行処理・旧形式aliasを含みません。

新規IDはOSの乱数からUUID v4を生成します。group/workspace/tab/pane/splitのIDは文書全体で一意で、nilは禁止です。保存したIDを読み直しで再採番しません。レイアウトの葉はtabのpane集合と一対一に一致し、分割比率は有限の0より大きく1未満。active tab、focused pane、zoom、group、全体focusの参照と所属も検証します。

上限は文書4MiB、JSON深さ48、レイアウト深さ16、実体8192、各文字列16KiB。NULを禁止しcwd/shellを非空にします。型からの構築にも同じ上限を適用し、JSON出力は有界writerで制限します。Unicodeは通常のUTF8、数値はRust/serdeの型で保持します。比率のf64を正確に読み戻すためserde_jsonのfloat_roundtripを使います。

エラーはInvalidJson / InvalidSession / LimitExceeded / Entropyの固定分類で、入力や資格情報を含めません。成功はshell起動や操作の認可を意味しません。

```sh
./scripts/smoke --session
```

productionのrelease exampleで新規UUID・分割・group/focus・保存の再読込と不正参照の拒否を確認します。外部fixture・旧版ソース・実state・ファイルI/Oを必要としません。拡張view、assistant所有、各サービスの履歴や高度なsidebar配置等は、親計画の各機能実装でcurrent型を追加します。このcoreライブラリだけで全製品の保存・復元が完成したとは扱いません。
