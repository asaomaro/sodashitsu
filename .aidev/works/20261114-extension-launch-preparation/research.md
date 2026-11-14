# 調査: 拡張の起動準備

## 調査の問い
- Q1: 既存の環境変数とPATH、現在URLの責任はどこか。
- Q2: Rust移行でprocess.execPathをNodeとして使えるか。
- Q3: 既存transportに渡す型は何か。

## 判明した事実 / 実装アンカー
- F1/A1: extensionLaunch.ts `buildExtensionEnv`はpaneEnv.ts `PANE_ENV_DROPPED`の17キーを除去し、拡張metadataを追加する。POSIXは完全一致。projectだけPATHの相対・空要素を除去し、全部空なら固定値へ。PATH未設定は追加しない。参照先と実SHAは fixtures/extensions/launch-environment.json sources。
- F2/A2: ExtensionHost.ts:1030–1032はbuilderの後に現在のserverUrlForExtensions()がtruthyならURLを追加する。古いURLを復活させない。
- F3/A3: client-core/src/node/pluginPackage.ts:357–359はuser登録にprocess.execPathを埋め込み、projectはnodeの名前を使う。Rust current_exeはNodeではないため、新JS登録には別のNode探索が必要。既存commandの書換は今回対象外。
- F4/A4: crates/extension-host/src/process/mod.rs `LaunchSpec`は絶対program/cwd、Vec<OsString> args、BTreeMap<OsString,OsString> envを要求する。spawnはenv_clearして起動する。既存transportはfeature processの明示選択でLinux限定。
- F5: scripts/generate-launch-oracle.mjsをrootが実行し、旧builder本体から72ケースを採取。import specifierだけ原本paneEnv.tsへ差し替えてNode26の型消去で直接実行。原本/適合後hashと実行Node版をfixtureに記録。全て合成値、実環境秘密は含めない。

## 影響範囲
- std準備module、環境oracleテスト、Node filesystemテスト、process統合fixtureとsmoke。登録/承認controllerは変更しない。

## 実現性 / リスク
- OS文字列を維持するstd APIで実現する。候補探索は存在/種別/実行bitだけでありNode真正性・versionの証明ではない。
- パス検査と実行の間の置換、PATHの絶対ディレクトリの信頼性、一般のAPI_KEYの引継ぎは承認境界で扱う。sandboxを提供しない。
- /proc/self/exeのdev/inodeで自己symlink/hardlinkを排除する。Linux外を拒否し他OSは後続backendへ。

## 実装時の注意 / designへの申し送り
- 新Node探索で候補の--versionを実行しない。明示パスの誤りをPATHで隠さない。
- user PATHの相対要素は明示cwd基準、projectは安全化したPATHで探索する。空project PATHの固定fallbackは旧builder互換。
- fixtureはUnicode文字列領域のみ。非UTF8はRust固有filesystem/envテストで別に検証する。
- 元repo/live process/stateを変更しない。GUIは無いためUI規範調査は非該当。
