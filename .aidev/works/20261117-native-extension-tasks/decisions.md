# 判断記録

## D1: server側のタスク依頼をfull/autonomousで進める
背景: 利用者の全機能native化指示と上位T7。成果物familyは3984f5dでlocal deliver済み。実process起動／保存／権限とUIを跨ぐためlightではない。charter無し。
決定: user-confirmation不要の間はrequirements→research→design→architecture／tasks以降を自律継続し、重要点検とtask local commitを行う。server taskを今回のslice、operator/desktopは上位の未完了として保つ。
理由・代替案: remote/desktop実体がまだ無い状態で機能を告知するstubや旧Node adapterを作らず、実際に使えるproducer→consumerを先に結ぶ。T7全体をこのworkだけで完了扱いにしない。
影響: 元repo／固定参照／実stateやモデル実行は不変更。試験はprivate agent実行体のみ。起動不可kindは実際の可否と形式を調査して明示する。

## D2: 既存の事実はrootが直読しresearchへ送る
固定参照TaskAgentLauncher.tsとdocs/extensions.md、plugin-agents.mdをrootがread-onlyで確認。実装のkindは5種類だが文書は2種類の古い説明を含み、引数形式と現在の導入可否の照合が必要。native Ports::NoServicesにはtask providerがなく、現在Hub/Source/PTYへの接点を確認してから仕様を確定する。既存のcamelCase／command stringや実行先fallbackは引き継がない。

## D3: 準備で得た既知task IDだけを開始する
候補: caller UUID付き単発startと期限付きdedup、またはprepare→既知IDのstart。有限journalで期限後の同じUUIDを新規扱いすると重複起動を再現し得るため、後者を採用する。prepareは指示snapshotと対象を確認するだけでpane/processを作らず、server発行IDを返す。startは既存recordしか受けず、期限後・lost lookupで新recordを作らない。これにより取消とUIの最終確認も同じ境界へ結べる。human gate無しのため方針とdesignを同じ自動承認ゲートで受ける。

## D4: 一度分のargvを保存せず、背景paneを先に保存する
通常apply_changeはprocessを保存より先に動かすのでtaskに流用しない。新paneを未起動で保存・公開してから再認可し、初回だけdirect argvでagentを起動する。指示body/argv/認証情報は保存しない。paneの通常起動programはLinuxの/bin/shとし、server再起動でtaskを再実行しない（現行Hub復元はそもそも未起動）。固定launcher pathを保存して後から起動する案は、拒否済みtaskでも通常Startでagentが動くため採らない。実際の初回agent kindはtask結果へ表示し、通常restartはシェルであることを利用者文書に明記する。

## D5: 指示snapshotとproject inodeを結び、初回cwdを保持する
path再読出しをagentに頼む案はfile置換を避けられない。64KiB以下のUTF8/NUL無しsnapshotを固定導入文＋argvで一回渡す。SelectedFileの安全なreadとproject identityをpinned directoryへ照合し、actual spawn closureもdirectory leaseを所有する。tmpの実PTY probeでproc FD cwdのLinux実現性を確認した。通常の保存cwdは人が指定したproject path、初回だけproc FD path。process argvは同じOS利用者から見られ得るという限界は残す。

## D6: 構造はpure task値／IO、実server制御、作者とUIの3境界
設計独立点検0件、12/12 AC入力対応を確認。process/保存/権限を跨ぐためarchitectureを挟む。Coreは既存PTYやControllerへ依存せず、実AuthorityとHub制御はserverだけへ置く。汎用process RPCや別の互換実行基盤は追加しない。各境界のsourceを段階的に点検できるが、実作者→GUI→保存→PTYの受入は家族全体の結合で確定する。

## D7: task familyを3子へ単層分割する
pure値/IO/domain、actual runtime/Hub、SDK/browserの順とする。各層は段階的に点検できるが、permissionと保存と実agent起動を作者UIから受け入れるには共同検証が必要で、単独deliverとはしない。数十fileを一度に点検する案を退け、01→02→03のproducer/consumerに固定する。親T4はtest/review/deliverで消化し、親codingは実行しない。各task local commit、途中push無しという利用者指示を継承する。
