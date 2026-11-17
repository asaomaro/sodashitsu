# current Vue apps / views / operations

VueからRust版の現在APIへ接続し、アプリ専用ペインと追加ビューを表示する。アプリはPTYを作らず、通常の端末は従来の入力・描画・resize所有を維持する。新規利用向けの現在形式だけを扱い、旧Node状態の取込みや互換readerは追加しない。

## 現在参照と所有

```mermaid
flowchart LR
 Client[実Client・session/接続世代] --> Catalog[AppClient: 現在catalog一つ]
 Catalog --> Projection[永続binding + run/anchor/完全名の照合]
 Projection --> Frame[既存DisplayClient/FrameHost/DisplayFocus]
 Dialog[アプリ/ビュー: 未送信選択と確認] --> Owner[AppOperations: immutable intent + known UUID]
 Owner -->|一度だけ送信| Client
 Client -->|既知IDの結果だけ読む| Owner
```

AppClientはvisible app/view/selector等の現在workspaceについて実readを一つ所有し、開始間隔は2秒以上。Source変更・workspace・実epoch・visibilityで現在参照を失効する。取消後もsettlementまで古いreadを所有し、次を重ねない。

AppOperationsはdialog外で最大32記録/実inflightを保持する。各known IDは累計30回×2秒まで自動read、その後は手動だけ。切断・timeout・閉dialogでmutationを再送しない。transportを試行した後のHTTP失敗だけからeffect noneと判定せず、実recordと不明を区別する。logoutでprivate UI履歴を消しても未完jobを放棄せず、disposeもjoinする。

## 表示と操作

mainは現在の宣言名（狭幅ではmobile名）、viewはinstance UUIDのhyphen無し名を使う。actual run＋anchor＋完全名に一致する面だけを一度mountする。初回幅観測前にdesktopを先に取得せず、通常面からmain/mobile/terminal予約名とview名を除く。本文/Entryのshadowは持たない。

7配置は固定枠。pane targetはそのpane内、tab targetはtab領域に置き、zoomでanchorが隠れても表示購読を保持する。端末購読/resizeにはappや隠れたanchorを混ぜない。既存FrameHost/DisplayFocusのtrusted engage/Escape/cooldownと現在leaseを共用する。

named native dialogはheading/Tab循環/確認cancel初期focus/live opener復帰を所有する。現在Source/run/digest/実epochが変わった確認は捨てる。schema/resultはtextで、raw paramsはbounded JSONのまま送るためu64を丸めない。非同期record.errorも固定理由文で表示し、status/effect/IDと作者errorを分ける。

アプリ/ビューを含むpane/tabはcurrent source revisionと実epochを確認してguarded App APIへ閉鎖を一送信する。workspace一括削除は対応providerがないため先にアプリ/ビューを閉じる案内を付ける。最後のworkspaceがなくても結果入口は利用でき、保持したIDの確認へ到達する。

## 検証と境界

unit308＋browser119=427unique（同じ試験の再実行は加算しない）、34selected negativesの実SFC/native build・指定失敗・exact復元、重要taskcheck6/cross、committed別worktree/別targetの起動確認を記録する。formal reviewの修正前理由未表示も実DOMで再現した。test-result/review/raw/restorationに根拠。

実Rust/Node SDKからnative session/grant/API/CLI/配信Vueへつなぐ入口は`smoke --apps`。現在のpanel4/band2上限内で同じview instanceを7配置へ動かし、project要件、共通counter、u64、通常restart/UUIDと停止/再開を確認する。純粋Vue fixtureはfake transportと明記し、実認可の代わりにしない。

家族全体の失効/保存IO/caller drop/cleanup matrix・親D4のCLI効果分類・全23恒久smoke/12AC受入は親に残る。上位の残業務/CLI/TUI/native desktop/media/Python/他OS/正式資源・配布まで終わったという主張はしない。
