# 判断 · LinuxでCodexの会話を同じ場所へ分岐する

- Codexの起動は固定TypeScript版と手元の実CLIにある `fork UUID --cd DIR` を使用する。
- 最初の工程はLinuxローカルの同じ作業場所への分岐を対象にする。作業場所を移すCodexの分岐と最初の知らせは、既存のClaude Codeと共通化できる境界を確かめてから受け入れる。
- 固定した配布版で通常管理、CLIと二つの表示の入口を確認する。通常の検証で実ユーザーの会話を開かない。
- Codexの確認IDだけに作業場所を含める。Claude Codeの端末版は、同じ場所の確認からworktreeの確認へ進んだ場合も同じ報告revisionで照合する。
