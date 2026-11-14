# 要件: 拡張プロセスの入出力と終了管理

## 背景 / 課題

利用者のRust移行とaidev autonomous継続指示に従う。全体W2aのうち行codecは完成したが、
実際のNode/Rustプロセスとの通信、遅い受け手、終了時の子孫/pipe回収はまだない。
入力は全体designの拡張runtime、旧ExtensionProcess/extensionLaunch、完了したextension-line-codec。

## 目的 / ゴール

隔離したテスト用Node/Rust子プロセスと通信でき、読まれない入出力で無制限にメモリを増やさず、
終了/失敗/handle破棄で自分が起動したプロセスとpipeを回収できる状態。

## ユーザーストーリー

- US1: 利用者として、拡張が止まったり入力を読まなくても基盤を巻き込まず終了できる状態にしたい。なぜならエージェント作業を保全したいため。（AC2,AC3,AC4）
- US2: 拡張開発者として、Node/Rustを同じ行通信で動かせる状態にしたい。なぜなら言語の変更を強制せず段階移行したいため。（AC1,AC5）
- US3: 保守担当者として、確認済みのOSと能力を区別したい。なぜなら未実装の承認/安全境界を完成扱いにしないため。（AC6）

## スコープ

対象: process transportの起動/stdio/有界queue/停止/exit/drop、実物のfixture processとsmoke。
最初のbackendはLinux/WSL2。Windows/macOSは能力を未実装と明示し、対応しないOSで黙って親だけを止める代替はしない。
対象外: 拡張設定の自動読込/承認/scope/Node探索/legacy command構築、JSONメソッドvalidation、rate/debt/coalescing/restart、配布、既存serverへの接続、実利用環境の停止。
対象OSの最終要件は変更せず、Windows/macOS backendは後続workで実装する。

## 機能要件

- 呼出側が明示したprogram/args/cwd/envで起動し、stdinへ1行ずつ書き、stdoutの行とstderr bytesを分離して受け取る。
- 入出力queueは件数/bytesを制限し、遅い消費者にはbackpressureを掛ける。
- 起動失敗、EOF/自然終了、入力stall、明示停止、dropを扱い、終了報告はqueue消費に依存しない。
- 停止時は子孫も対象にし、親のpid/pgidが再利用された別processへ後から合図を送らない。

## 非機能要件 / 制約

- Nodeは既存拡張の実行と開発検証に使う。Rust子processやtransport自体の実行にはNode不要。
- async process I/Oで拡張ごとの常駐OS threadを増やさない。必要な機能だけをopt-inできる。
- 全体designの性能予算は維持するが、このworkの成功をformal性能受入としない。
- 制限値/停止時間は旧定数を根拠に固定。少なくともstdinは512行/8MiB、write stall30秒、grace2秒、stop上限3秒を設計入力とする。
- 参照repo/稼働state/既存paneを変更しない。別processをOS sandboxと表現しない。

## 完了条件 (受け入れ基準)

- [ ] AC1: 実物のRust/Node fixtureを起動し、複数行/分割UTF8/不正行/EOFをやり取りでき、stdoutとstderrが混ざらない。
- [ ] AC2: stdinの件数/bytes/全書込中も含む有界性とstdout/stderrのbackpressureを検証し、待ち状態でも停止できる。
- [ ] AC3: 明示停止/自然終了/dropでpipeとprocess groupを回収し、SIGTERMを無視する子孫も強制終了する。停止完了は出力queueの消費に依存しない。
- [ ] AC4: 起動失敗/IO failure/write stall/stop timeoutを区別し、終了後send拒否とwait/stopの再呼出を安全に扱う。自然終了時の読残しも上限付きで回収する。
- [ ] AC5: releaseビルドの実process smokeを作業フォルダ外で行い、既存frame/lineのテストとsmokeを維持する。
- [ ] AC6: fmt/clippy/tests/build、独立taskcheck/cross/reviewを通し、Linux/WSL2の検証結果と未実装OS/host機能、必要な開発/実行依存を文書に残す。

## 調査不足の自己評価

子孫終了/自然exit/DropとTokioのreapの境界はresearchで確認する。GUIは追加しない。
process監督とI/O taskの状態所有が複雑なためarchitecture工程を挟む。
