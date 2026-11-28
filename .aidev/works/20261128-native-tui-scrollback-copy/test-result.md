# 検証記録（codingの共通検証完了・正式test工程前）

固定正例は candidate-v5 の `soda` SHA-256 `cbf5455b4660cf3f47339aa0f9d3815de75d744cfadd7fbd87e5ef4fe10214b7`。Web配布assetを生成してからRustへ埋め込み、同じ保存バイナリで検証した。負対照2件と各復元正例の組を確認済み。crossは指摘0件。正式test工程・最終独立レビューは未完了。

## 完了した検証

- fmt・Web build・製品 release locked build: 終了0。
- Web protocol/terminal 58件、terminal render 12件、TUI 205件、server terminal_stream 14件: 合計289件成功。serverの既存ignore 1件は成功数に含めない。
- 埋込みWebの必須行メタデータ: 型確認と実ブラウザ1件成功。欠落・型違い・矛盾の拒否、接続し直した後の新しい実出力を確認した。
- native GUI通常起動 r7: 実Kitty/X11 clipboardと実OpenSSHで、ローカルとBの検索、単語・ドラッグ選択、全角折返しの空き除去と実空白保持、レール、マウスモード、上限、再接続・run交代、退出と端末復元を確認した。
- ReturnFence: 私設Sodaの復帰描画write入口で旧キー・貼付け58byteを投入。描画後のFIONREADは2回、旧read 0byte・残量58byte、入口停止からdetachまで3.6ms。旧入力0件、新入力1件をBの実PTYログで確認し、A不変・同じB runも確認した。新ACKを止めたという意味ではなく、仕様上再利用できる既存ACKでの試験。
- 保存先指定 r1: 通常起動と同じ全経路が成功。許可拒否 r1: 番兵clipboardを保持。Signal r1: 外側・製品側termiosと9モードを復元し、サーバーPTY継続。

## 負対照と復元

全角padの抽出条件だけを除いた変異はビルド成功し、期待 `x` 131文字+`界` に対して実コピーが `x` 131文字+空白+`界` となり、意図した比較で失敗した。ソース・asset・製品バイナリを正例へ完全復元した後の試験は、別箇所のlocal wheel dragの操作同期で停止したため、この時点では負対照の組を受入済みにしなかった。このfixtureを補強し、保存した同じ変異バイナリで意図した不一致（終了1）、同じ保存正例で全経路成功（終了0）を確認した。最終fixture r8で負対照と復元正例の組が成立した。

入力復帰ではsuspendを維持した直後に旧モードをreadyへ戻す一条件だけを追加した。最終fixture r9で、同じB run・A不変、新入力1回、旧キー・旧貼付け各1回の実PTY受信を記録してから意図した失敗（終了1）を確認した。同じ保存正例は終了0、旧キー・旧貼付け各0回・新入力1回であった。FIONREADの観測は変異1回・正例2回。ソース・asset・正例バイナリの完全復元を確認済み。最初のr1は新入力の実到着前に失敗させていたため、補強したr9を正式な負対照とした。通常起動r1–r6のfixture失敗とブラウザr1–r2のlocator/操作失敗は成功数に加算していない。各修正はテスト側に限定し、製品・依存・asset・バイナリの一致をハッシュで確認して既存の未影響結果だけを保持した。

原記録は `.git/aidev-notification-fixtures/tui-scrollback-primary/` と `tui-scrollback-verification/` に保存した。非機密のコマンド・終了コード・観測・source hash・全tool応答を [coding-validation.json](evidence/coding-validation.json)、16本の生ログを [coding-validation.log](evidence/coding-validation.log) に収録した。画面は [全角行の選択](evidence/copy-wide-selection.png)、[単語選択](evidence/copy-word-selection.png)、[pad変異の失敗](evidence/negative-pad-screen.png)。秘密鍵・資格情報・state・バイナリは含めない。

## 観測の限界

Linux x86-64の私設Kitty/SSH/PTYが対象。全端末・他OS・VTE・OS clipboard helperの受入は主張しない。マウス設定の16byte writeを実PTYで途中停止させる対照は成立せず、部分設定の実観測成功とはしていない。設定前の復元台帳、取消・ゼロwrite、およびOSCの実部分writeの検証とは区別する。追加の独立synthetic ptrace 4条件は計測helperの確認で、製品の成功数に含めない。

### 全角pad変異の生出力（最終fixture r8）

```text
AssertionError: wide-wrap-clipboard: clipboard bytes mismatch: expected b'xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\xe7\x95\x8c', got b'xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx \xe7\x95\x8c'
```

同じfixtureの復元正例 `negative-pad-v5-fixture-r8-restored-positive` は終了0。変異版の実コピーだけが余分な空白を含む。ソース1536件・配布asset・保存正例のハッシュ一致を主担当が再確認してから次の変異へ進んだ。

### 入力復帰変異の生出力（最終fixture r9）

```text
AssertionError: return-fence input leaked into PTY
```

生の受信deltaと件数、B run/A不変はevidenceの `return_fence_observation`、syscall入口と投入・read・FIONREAD・detachは `return-trace.json` の収録値で照合できる。最終の保存先指定起動もr9で全経路終了0。許可拒否・Signalは、変更箇所より前に退出する実行済みprefixが最終driverとbyte一致すると確認し、重複実行せず既存成功を引き継いだ。
