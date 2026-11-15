# レビュー

## タスク点検ログ
T1 R1 native_rpc_taskcheck: CHECK: ok / FINDINGS: 0。native core→Store→Controller→Registeredの直結、strict非上書き/lease/取消/accepted所有/失効/再checkと全consumerを独立点検。

## cross
- [should][conv:-] docs/native-json.md:3 / docs/extensions-rpc.md:29 にconsumer接続前の説明が残存。対応: 直接接続/export解除済みと未使用file物理削除を区別して同期（R1）。
R2 CHECK: ok / FINDINGS: 0。2文書の指摘解消を独立再点検。
