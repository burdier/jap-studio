"""Fail on lost coverage, reference drift or more mismatched events per piece."""
from pathlib import Path
import sys, csv, json

def snapshot(path):
    rows = {}
    with open(path, newline='') as stream:
        for r in csv.DictReader(stream):
            name = r['file']
            if name in rows or 'pending' in (r['reference'], r['render']):
                raise ValueError('Incomplete or duplicate job ' + name)
            stages = []
            for stage in ['import', 'write', 'roundtrip']:
                if r.get(stage) in ['exact','different']:
                    expected, actual, exact = (int(r[stage+'_'+k]) for k in ('expected','actual','exact'))
                    stages.append([expected-exact, actual-exact])
                else:
                    stages.append(None)
            rows[name] = [r['reference']=='ok', r['parser']=='ok', r['render']=='ok', *stages]
    return rows

baseline = Path(__file__).with_name('mutopia.json')
current = snapshot(sys.argv[1])
if sys.argv[2:] == ['--print-snapshot']:
    print(json.dumps(current, indent=None, sort_keys=True).replace('], "ftp/', '],\n"ftp/'))
    sys.exit()
previous = json.loads(baseline.read_text())
if current.keys() != previous.keys():
    sys.exit('Corpus changed. Use the pinned revision and all rows.')
failed = 0
for name, old in previous.items():
    now = current[name]
    if (any(before and not after for before, after in zip(old[:3], now[:3]))
        or any(a is not None and (b is None or b[0] > a[0] or b[1] > a[1])
               for a, b in zip(old[3:], now[3:]))):
        print(name, old, '->', now)
        failed += 1
print(len(current), 'scores checked,', failed, 'regressions')
sys.exit(int(failed > 0))
