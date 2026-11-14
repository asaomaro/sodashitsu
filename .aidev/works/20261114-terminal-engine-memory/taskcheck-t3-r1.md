CHECK: findings
FINDINGS: 2
- [should] stdin flush BrokenPipe後のfinally closeが再flushして例外となり採取済みrecordを失う — tools/perf/terminal_engine_memory.py:101-121 [conv:-]
- [should] checkout HEADをcandidate sourceHeadと表示し古いbinaryまで同commitと誤認する — tools/perf/terminal_engine_memory.py:188-190 [conv:-]
