# 判断記録

## D1: 独立するT2を先に実装する
依存行ではT1/T2とも依存無しである。actual processの所有接点を先に確定するため、T2を先に実装した。通常startも同じPreparedStart::activateへ結び、使用しないplaceholderやdead-code抑制を作らない。Core InitialLaunch consumerができたためworkspace/serverに実path依存を登録した。

## D2: taskの初回program/argv/cwdはopaque launchを正にする
callerが渡す通常SpawnSpecのprogram/argv/cwdをactual blocking closure内でInitialLaunchから上書きする。opaque launchはそのclosureへmoveし、Pty::spawn終了後に明示dropする。FD pathの文字列だけをfutureに持たせる案はcaller Drop時のFD再利用を防げないため採らない。env/geometryと通常lease/reapは既存owner処理へ繋ぐ。new unsafe/PTY kernel変更無し。
