# Rust版の端末フレーム

端末のbinary frameは単一のnative形式です。旧Node形式の読取・判別・切替を含みません。このbinary形式は現在の診断CLI/libraryで使います。製品の継続PTY描画は[serverのsemantic JSON購読](server-runtime.md)を使い、clientへapp VTを再解析させません。Vueのcurrent adapterは後続です。

headerは20byteで、順にmagic `SD`（2byte）、version `1`（1byte）、type（1byte）、pane UUID（16byte、network順）です。nil UUIDを拒否します。対象paneの実在と操作権限はserver側で検査する責務が残ります。

| type | body |
|---|---|
| 1 OUTPUT | 任意のPTY出力bytes |
| 2 SNAPSHOT | cols:u16LE、rows:u16LE、UTF8 text |
| 3 INPUT | 任意の入力bytes |

寸法は1〜65535。frame全体の上限は4MiBです。raw input/outputをUTF8へ変換しません。snapshotは厳格なUTF8で、不正なbyte列を拒否し、先頭BOMを含む文字列をそのまま保持します。Rust decode APIはbodyとtextを借用し、UUIDは値として返します。encode APIもUuidを受け、追加・確保前に総量を検査します。

切れたheader、不明magic/version/type、nil、不正snapshot/上限超過は固定エラーで拒否します。エラーへ入力内容を含めません。

```sh
./scripts/smoke --frames
./target/release/sodactl debug frame-inspect --file /path/to/frame.bin
./target/release/sodactl debug frame-inspect --hex 53440101111111111111411181111111111111114869
```

診断CLIは成功時にversion/type/paneIdとbodyをJSONでstdoutへ返します。失敗はstderrのJSON、終了コードはIO1、引数・容量・frame2、成功0。frame失敗のnameはFrameErrorです。開発診断のfile/hex入力は共有16MiB上限ですが、frame decoderは4MiBを超えた時点で拒否します。旧`compat`コマンド別名はありません。

`debug line-inspect`も通常のNDJSON行の診断に使えます。hostのline codec、JSON/拡張もnative coreへ一本化しています。現行smokeはauth/domain/frameのnative入口を使い、旧source比較用fixtureを読みません。
