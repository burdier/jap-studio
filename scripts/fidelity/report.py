"""Report independent checks for each pipeline stage. Do not drop failed inputs."""
import csv, sys, subprocess, collections, re
from pathlib import Path

refs, run, tool = map(Path,sys.argv[1:4])
rows=[]
jobs=[]
def status(folder):
    return (folder/'status').read_text() if (folder/'status').exists() else 'pending'
for line in Path(str(run)+'.tsv').read_text().splitlines():
    name,error=line.split('\t',1)
    ref,actual=refs/name,run/name
    row=dict(file=name,reference=status(ref),parser=error or 'ok',render='skipped' if error else status(actual))
    rows.append(row)
    if error:continue
    for stage,a,b in [('import',ref/'out.midi',actual/'notes'),('write',actual/'notes',actual/'out.midi'),('roundtrip',ref/'out.midi',actual/'out.midi')]:
        if stage!='write' and row['reference']!='ok':continue
        if stage!='import' and row['render']!='ok':continue
        jobs.append((row,stage,f'{a}\t{b}\n'))
output=subprocess.run([str(tool.resolve())],input=''.join(j[2] for j in jobs),capture_output=True,text=True,check=True)
for (row,stage,_),line in zip(jobs,output.stdout.splitlines(),strict=True):
    cols=line.split('\t')
    if len(cols)!=6:
        row[stage]=line
        continue
    row[stage]='exact' if cols[0]==cols[1]==cols[3] else 'different'
    for field,value in zip(['expected','actual','attacks','exact','missing','extra'],cols):
        row[stage+'_'+field]=value
with Path(str(run)+'.csv').open('w',newline='') as f:
    writer=csv.DictWriter(f,fieldnames=list(dict.fromkeys(k for row in rows for k in row)))
    writer.writeheader()
    writer.writerows(rows)
for k in ['reference','parser','render','import','write','roundtrip']:
    print(k,collections.Counter(re.sub('Line [0-9]+: ','',r.get(k,'unchecked')) for r in rows).most_common(6))
