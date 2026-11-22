# 調査 · Linuxのネイティブ立ち絵

## 調査の問い

既存の素材、表示寸法と通常の終了経路を特定する。GTK内での描画と実ウィンドウでの確認方法を調べる。

## 判明した事実

固定TypeScript参照は `176b20258b2082fa92b70abebc07e08e3023caef`。同リビジョンの以下の実装を照合した。

- `packages/desktop-assistant/src/builtinCharacters.ts`。男性船長、女性船長、ロボット船長、操舵室アイコンのID、名前、元の素材、可視枠を定義する。既定のフォールバックは女性船長。
- `packages/desktop-assistant/assets/captain-images.json`。3枚の透過PNGはSodashitsu向けに生成した元素材。操舵室アイコンは製品自身のロゴを元にしたSVG。SVGは論理64のviewBoxと実体サイズ256を持つ。
- `packages/protocol/src/desktopAssistant.ts` の `DesktopAssistantPreferences`。立ち絵の大きさは64〜512で既定値192。
- `packages/desktop-assistant/src/geometry.ts::characterBounds`。素材の縦横比に合わせ、指定サイズが見えている部分の長辺になる。GTK版でもこの計算を使う。
- RustのLinuxデスクトップはGTK 3で一つの窓とイベントループを所有する。同じGTKクレートがGdkPixbufを公開する。選択した静的素材の読取り、切り抜き、倍率変換、ネイティブ描画にはGTKの既存依存を使える。
- 隔離X11環境ではGIの `Gdk.pixbuf_get_from_window` が使用できる。GTKのアクセシビリティで画像の境界と対象のPIDを取得し、X11から画素を読み、選択された素材の可視部分と照合できる。SDKとGTKの実ライブラリが揃う現行環境で検証する。

## 実装アンカー

- Rustの `crates/desktop-assistant/src/main.rs::linux::run` が操作を選ぶ。会話の `conversation_window::window` と設定の `settings_window::window` はネイティブの「閉じる」ボタンを持ち、ウィンドウのdestroyからGTKのイベントループを終了する。通常のGTKウィンドウではウィンドウマネージャーの閉鎖操作も同じ終了ライフサイクルを通る。
- Rustの `scripts/desktop_accessibility.py::Screen` が実GTKウィンドウをPIDで識別して閉じる。 `scripts/smoke_terminal_clipboard.py::x11` がユーザーのX11と隔離されたディスプレイを作る。

## 設計への申し送り

画像の縦横比は素材に固有で、可視枠から計算する。素材選択は起動時で完了するため、保存や確定の操作はない。GTKの通常ウィンドウ、標準の閉じるボタンと通常のフォーカス移動が使える。
