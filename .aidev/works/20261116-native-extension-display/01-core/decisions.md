# 決定記録

## D1: 親producer境界を継承し、正式確認をtest/reviewで消化する
- 背景: 親の全13ACと4子境界/直列依存が確定している。01-coreは現在wire/modelとhostの弱い/同期接点だけを提供する。
- 決定: T1〜T5を重要taskcheck後に各local commit、T6はtest/reviewで消化しcoding承認時は未チェックでよい。実server/SDK/screen/rendererの結合はこの子で受入しない。
- 理由/影響: root実装/一次照合・別context doccheck/taskcheck/cross/fresh finalを維持し、mockの単独契約を実機能と偽らない。review後は02へ自動前進し、途中push/PRをしない。
