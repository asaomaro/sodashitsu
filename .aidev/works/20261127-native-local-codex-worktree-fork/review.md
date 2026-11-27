# 点検 · LinuxでCodexの会話を新しいworktreeへ分岐する

## タスク点検ログ

- T1。確認ID、元プロセスとcwd、Gitの確認版、開始資格、確定checkoutから子の物理起動までをTerra mediumの独立コンテキストで確認した。指摘0件。
- T2。子の別UUIDと物理報告元、PTY前面と空入力、報告世代と手動入力、本文とEnterの各書込みをTerra mediumの独立コンテキストで点検した。実PTYで判明した内部の読取り経路を修正し、通常管理の資格要件と二段の書込み境界を限定再点検した。残指摘0件。
- T3。CLI・Vue・端末版の既存のworktree選択、確認IDと通知、操作IDと子run、取り消し・入力、Codex・Claude Codeの既存分岐をTerra mediumで独立点検した。修正後のChromium試験も確認し、指摘0件。
- 横断点検。共通の確認ID、Gitの確定先、起動元会話と子の報告世代、通知の二段書込みと一回限りの確定、各入口と登録スモーク・利用手順の整合をTerra mediumで点検した。指摘0件。
