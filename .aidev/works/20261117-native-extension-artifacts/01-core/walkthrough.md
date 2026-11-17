# レビューガイド: artifact Core

current値→実Linux FD→有限owned IOのproducer。製品認可は後続serverが担当する。

- `src/types.rs`／`request.rs`: decimal stringのexact整数とcurrent strict型、相対literal path、秘密token非表示。
- `src/file.rs`: rootとfileの2FDを保持し、相対chainはidentityを再確認。NOFOLLOW／NONBLOCKで特殊fileを拒否し、64KiB preadの前後でmetadata／ctime／取消を確認。
- `src/io.rs`: actual4／queue8、caller futureの取消とOS仕事の実完了を分ける。Managerがblocking jobをjoinし、shutdown待機futureが消えてもJoinHandleを保持する。

36 unique／9負対照の証拠と未結合の境界はtest-resultを参照。Metadata検査はimmutable snapshotではなく送信済みbyteは撤回できない。kernel syscallの絶対停止時間を保証しない。Source／実認可／HTTP／SDK／browserの結合は親へ残す。
