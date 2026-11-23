# テスト結果 · Linux基盤の配布、更新と復旧

WSL2 Linux `6.6.87.2-microsoft-standard-WSL2`、GNU libc 2.39、x86_64で、互いに独立したビルド用一時ツリーから二つの通常配布物を生成した。配布の前にCargoが異なるソースの成果物を使い回せないよう分離を修正した。修正前の二つの配布物は同じ `soda` SHA-256になり、試験が拒否した。修正後は `soda` とアーカイブのハッシュが異なる。変更対象を含まない `sodactl` のハッシュは一致した。 [共有ターゲットでの失敗](evidence/shared-cargo-target-negative.log)仕様、実行物、手順のGit版とファイルサイズはmanifestに記録した。

| 配布内のソース | アーカイブSHA-256 |
|---|---|
| `0df246ee25e8a03513f7ae9abc67b366f06ad349` | `6b19d0f4fc44b8c1d3585360e52d6079c2847b0f45094776f25395e953e1c2c4` |
| `836cfff661ab815367148a7ee1f9a15983e3c829` | `ce3de81893e4534df6a18fd8199073290240750f06ded2b9a1b38466390de097` |

[旧版manifest](evidence/baseline-manifest.json) [新版manifest](evidence/candidate-manifest.json) [配布からの実試験](evidence/packaged-linux-smoke.log)。ローカル成果物は `target/linux-core-release/`。

- AC1。新しい展開先で、2実行ファイルと同梱手順の全バイト、バイナリの実行権限、コミットと対象を照合した。実行時のPATHは版のbinだけ。追加NodeなしでCLI、認証、組込みVueとサーバーが起動した。両版のHTTP配信HTMLとJavaScriptは対応する固定Git版の内容に一致した。
- AC2。新規状態でCLIの認証と読取り、実PTYの通常送受信、停止時のペインプロセスの終了、同版での再起動と別runを確認した。
- AC3。別配布物の切替を試し、先に占有済みの隔離ポートへの起動を拒否させた。保存と認証ファイルはバイト一致。旧版で復旧でき、その後新版で同じ状態を開き、ペインを違うrunで操作できた。新版を2つの実TTYからサーバー未起動の別stateで起動し、一回のトークン発行、実入力、確認済みの停止と再起動を観測した。

配布手順の変更、Nodeの実行時非依存はコアの既定機能に限る。GNU libcが異なる配布先、Linux以外、デスクトップ・音声・個別拡張の同梱と異なる状態形式への切替は別の検証が必要。Pythonの最適化モード、未隔離の補助呼出しを採取前に拒否する負例も通った。
