# テスト結果 · LinuxでCodexの会話を同じ場所へ分岐する

## サーバーと事前確認

- 実PTYで認証済みの子フック、同一runの作業場所の変更、以前の確認IDと確認なしの開始の拒否、Codexのworktreeを直接要求したときの子とGitの変更0件を確認した。
- 空白と単一引用符のある固定実行ファイルと作業パスを使った。引用後のLinuxの1行に収まらないパスは子の作成前に拒否し、通常のパスはシェルから `fork UUID --cd DIR` の順に一度届いた。子はCodexの許可待ち、準備完了、通常入力を順に観測した。全量を受理した子だけの分岐注記を確認した。
- Rustの分岐関係22件とVueクライアント149件が通過した。先行する配布候補でClaude Codeの同じ場所、従来のworktree、最初の知らせを実端末で確認した。

## 失敗の証跡

Codexのフックを受け付けても物理元をClaude Codeにしか記録しない候補では、次の応答になった。現行の認証フックでCodexの物理元を結線した後、同じfixtureが通った。

```text
AssertionError: {'id': 13, 'result': {'reason': 'reported_agent_changed', 'status': 'unavailable'}}
ok Codex fork: physical cwd revisions, strict checkout rejection, quoted argv, readiness and real child input
```

Codexに対応しない、別の固定配布版でも同じ報告を受けて `wrong_engine` を返すことを確認した。
