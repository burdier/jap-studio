"""Offline corpus runner. The only compiler input is inside an isolated namespace."""
import concurrent.futures, os, re, shutil, subprocess, sys, tempfile
from pathlib import Path

def sources(root):
    for path in sorted((root/'ftp').rglob('*.ly')):
        data = path.read_bytes()
        if (re.search(rb'(?im)^\s*license\s*=\s*"CC0-1.0"', data)
                and b'\\include' not in data and b'\\midi' in data):
            yield path

def engrave(source, dest):
    dest.mkdir(parents=True, exist_ok=True)
    lp = Path(shutil.which('lilypond')).resolve().parents[1]
    with tempfile.TemporaryDirectory(dir=dest) as tmp:
        job = Path(tmp).resolve()
        shutil.copyfile(source, job/'input.ly')
        args = ['bwrap','--unshare-all','--die-with-parent','--new-session',
                '--ro-bind','/usr','/usr','--symlink','usr/lib64','/lib64',
                '--symlink','usr/lib','/lib','--ro-bind','/etc/fonts','/etc/fonts',
                '--ro-bind',str(lp),'/lp','--tmpfs','/tmp','--dev','/dev','--proc','/proc',
                '--bind',str(job),'/job','--chdir','/job','--clearenv','--setenv','HOME','/tmp',
                '--setenv','PATH','/lp/bin:/usr/bin','--setenv','LANG','C.UTF-8',
                '/usr/bin/prlimit','--as=1610612736','--fsize=33554432','--cpu=25',
                '/lp/bin/lilypond','-dno-point-and-click','-o','out','input.ly']
        try:
            with (dest/'log').open('wb') as log:
                status = subprocess.run(args, stdout=log, stderr=log, timeout=40).returncode
        except subprocess.TimeoutExpired:
            return 'timeout'
        if status:
            return 'compile error'
        for suffix in ['pdf', 'midi']:
            path = job/('out.'+suffix)
            if path.is_symlink() or not path.is_file() or len(list(job.glob('*.'+suffix))) != 1:
                return 'missing or multiple '+suffix
            shutil.copyfile(path, dest/path.name)
        return 'ok'

def reference(path):
    folder = out/path.relative_to(root)
    result = engrave(path,folder)
    (folder/'status').write_text(result)
    return result

if __name__ == '__main__':
    root,out = map(Path,sys.argv[1:3])
    with concurrent.futures.ThreadPoolExecutor(4) as pool:
        for n,status in enumerate(pool.map(reference, sources(root)),1):
            print(n,status,flush=True)
