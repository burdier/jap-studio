"""Compile only successful imports into separate PDF and MIDI pairs."""
from corpus import engrave, Path, concurrent, sys
root=Path(sys.argv[1])
def run(line):
    name,error=line.rstrip('\n').split('\t',1)
    if error:return
    folder=root/name
    status=engrave(folder/'score.ly',folder)
    (folder/'status').write_text(status)
    print(name,status,flush=True)
with concurrent.futures.ThreadPoolExecutor(3) as pool:
    list(pool.map(run,Path(str(root)+'.tsv').read_text().splitlines(True)))
