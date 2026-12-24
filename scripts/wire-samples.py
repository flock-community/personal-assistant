"""Picks the wire samples of crates/adapters/tests/fixtures/wire/samples.json from a PA_WIRE_CAPTURE file.

Usage: wire-samples.py <capture.jsonl> <samples.json>

Each captured exchange is matched to its endpoint in contract/session.ws. Per endpoint and status it keeps up to four
bodies whose shape (the paths of the JSON and the type at each) no kept body already covers, the largest first.

The suite mints random UUIDs, so bodies are compared with their UUIDs, the short ids the audit export makes of them
(`Session 2026-09-24 6fce`, `User · e3551e9c`) and times masked, and the UUIDs and short ids of the samples are
numbered in the order they first appear: two runs write the same file.
"""

import json
import re
import sys

CAP = 4
UUID = re.compile(r'[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}')
SHORT = re.compile(
    r'(\b(?:Session|Thread|Relation|Message)\b[^\n"|\]]*? |(?:User|Assistant) (?:·|\\u00b7) )'
    r'([0-9a-f]{8}|[0-9a-f]{4})(?=\.md|\||\]|"|\\n)'
)
TIME = re.compile(r'\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d+)?(?:Z|[+-]\d{2}:\d{2})')


def endpoints(contract):
    found = []
    pattern = r'endpoint (\w+) (GET|POST|PUT|DELETE) (?:(\w+) )?(/(?:[^\s#?{]|\{[^}]*\})*)(?:\s*[#?]\s*\{[^}]*\})*\s*-> \{(.*?)\}'
    for m in re.finditer(pattern, contract, re.S):
        name, method, request, path, body = m.groups()
        template = re.sub(r'\{(\w+): \w+\}', r'{\1}', path)
        found.append({
            'name': name,
            'method': method,
            'request': request,
            'responses': {int(s): t for s, t in re.findall(r'(\d{3}) -> ([\w\[\]]+)', body)},
            'match': re.compile('^' + re.sub(r'\{[^}]+\}', '[^/?]+', template) + r'(\?.*)?$'),
            'literal': len(re.sub(r'\{[^}]+\}', '', template)),
        })
    return found


def shape(value, path='', out=None):
    out = set() if out is None else out
    if isinstance(value, dict):
        out.add((path, 'object'))
        for key, field in value.items():
            shape(field, f'{path}.{key}', out)
    elif isinstance(value, list):
        out.add((path, 'array' if value else 'empty'))
        for item in value:
            shape(item, path + '[]', out)
    else:
        out.add((path, type(value).__name__))
    return out


def masked(body):
    text = UUID.sub('U', json.dumps(body, sort_keys=True))
    return TIME.sub('T', SHORT.sub(lambda m: m.group(1) + 'S', text))


def numbered(text):
    ids, shorts = {}, {}
    text = UUID.sub(lambda m: ids.setdefault(m.group(), f'00000000-0000-4000-8000-{len(ids) + 1:012x}'), text)
    return SHORT.sub(
        lambda m: m.group(1) + shorts.setdefault(m.group(2), f'{len(shorts) + 1:0{len(m.group(2))}x}'), text
    )


def order(body):
    text = masked(body)
    return -len(text), text, numbered(json.dumps(body, sort_keys=True))


def pick(bodies):
    kept, shapes = [], []
    for body in sorted(bodies, key=order):
        covered = frozenset(shape(body))
        if not any(covered <= other for other in shapes):
            shapes.append(covered)
            kept.append(body)
    return kept[:CAP]


def main(capture, out):
    eps = endpoints(open('contract/session.ws').read())
    seen = {}
    for line in open(capture):
        exchange = json.loads(line)
        candidates = [e for e in eps if e['method'] == exchange['method'] and e['match'].match(exchange['path'])]
        if candidates:
            endpoint = max(candidates, key=lambda e: e['literal'])
            seen.setdefault((endpoint['name'], exchange['status']), (endpoint, []))[1].append(exchange)

    responses, requests = [], []
    for (name, status), (endpoint, exchanges) in sorted(seen.items(), key=lambda kv: (kv[0][0], str(kv[0][1]))):
        body_type = endpoint['responses'].get(status)
        if body_type and body_type not in ('Unit', 'Bytes'):
            for body in pick([x['response'] for x in exchanges]):
                responses.append({'endpoint': name, 'status': status, 'type': body_type, 'json': body})
        if endpoint['request'] and endpoint['request'] != 'Bytes' and 200 <= status < 300:
            for body in pick([x['request'] for x in exchanges if x['request'] is not None]):
                requests.append({'endpoint': name, 'status': status, 'type': endpoint['request'], 'json': body})

    with open(out, 'w') as file:
        file.write(numbered(json.dumps({'responses': responses, 'requests': requests}, indent=1, sort_keys=True)))
        file.write('\n')
    print(f'{len(responses)} responses, {len(requests)} requests')


if __name__ == '__main__':
    main(*sys.argv[1:])
