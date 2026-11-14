#!/usr/bin/env python3
"""Validate inventory structure and exact synthetic input provenance; no reference execution."""
from pathlib import Path
import json
import sys

if not __debug__:
    raise SystemExit('compat validation requires assertions enabled')

root = Path(sys.argv[1] if len(sys.argv) > 1 else 'fixtures/contracts')
manifest = json.loads((root / 'manifest.json').read_text())
rows = json.loads((root / 'inventory.json').read_text())
cases = [json.loads(line) for line in (root / 'rpc-params.ndjson').read_text().splitlines()]
required = {'id', 'transport', 'method_or_path', 'source', 'request_fixture', 'response_fixture',
            'error_fixtures', 'events', 'auth_scope', 'owner', 'os', 'stage', 'status'}
inputs = {'null': None, 'array': [], 'empty': {}, 'ids': {
    'workspaceId': '00000000-0000-4000-8000-000000000001',
    'tabId': '00000000-0000-4000-8000-000000000002',
    'paneId': '00000000-0000-4000-8000-000000000003',
    'machineId': '00000000-0000-4000-8000-000000000004', 'name': 'synthetic'}}
assert manifest['inputs'] == inputs
assert manifest['schemaVersion'] == 1
assert len({r['id'] for r in rows}) == len(rows)
assert len(rows) == manifest['wsMethods'] == 285
assert len(cases) == manifest['paramsCases'] == manifest['wsMethods'] * 4
assert len({c['caseId'] for c in cases}) == len(cases)
sources = {s['path']: s['sha256'] for s in manifest['sources']}
assert len(sources) == len(manifest['sources'])
by_method = {r['method_or_path']: r for r in rows}
for row in rows:
    assert required <= row.keys()
    assert row['transport'] == 'ws-json'
    assert row['status'] in {'captured', 'blocked'}
    assert row['source']['file'] in sources and row['source']['line'] > 0
    assert row['response_fixture'] is None and row['auth_scope'] is None and row['events'] is None
    assert row['coverage']['response'] == row['coverage']['auth_scope'] == row['coverage']['events'] == 'unmapped'
for case in cases:
    assert {'schemaVersion', 'sourceCommit', 'sourceFileSha256', 'oracleRuntime', 'caseId',
            'request', 'expected', 'normalization', 'limitations'} <= case.keys()
    assert case['schemaVersion'] == 1 and case['sourceCommit'] == manifest['sourceCommit']
    assert case['oracleRuntime'] == manifest['oracleRuntime']
    method = case['request']['method']
    assert method in by_method
    kind = case['caseId'].removeprefix('rpc:' + method + ':')
    assert kind in manifest['inputs']
    assert case['request']['params'] == manifest['inputs'][kind]
    assert case['sourceFileSha256'] == sources[by_method[method]['source']['file']]
    assert case['normalization'] == [] and case['limitations']
    expected = case['expected']
    assert isinstance(expected, dict)
    if expected.get('blocked') is True:
        assert set(expected) == {'blocked', 'reason'} and isinstance(expected['reason'], str)
    else:
        assert type(expected.get('success')) is bool
        if expected['success']:
            assert set(expected) == {'success', 'data'}
        else:
            assert set(expected) == {'success', 'issues'} and isinstance(expected['issues'], list)
            assert expected['issues']
            for issue in expected['issues']:
                assert set(issue) == {'code', 'path', 'message'}
                assert isinstance(issue['code'], str) and isinstance(issue['path'], list)
                assert isinstance(issue['message'], str)
for row in rows:
    blocked = any(c['expected'].get('blocked') is True for c in cases if c['request']['method'] == row['method_or_path'])
    assert (row['status'] == 'blocked') == blocked
print(f'contracts: structure/provenance/synthetic inputs passed ({len(rows)} rows, {len(cases)} cases)')
