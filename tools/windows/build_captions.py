"""Build just the offline captions edition. No model, network or runtime bundle."""
from pathlib import Path
import hashlib
import os
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
PAGE = ROOT / '00_立即体验.html'


def build(out):
    out.mkdir(exist_ok=True, parents=True)
    exe = out / 'Course2MD-Captions.exe'
    html = exe.with_suffix('.html')
    sums = out / 'SHA256SUMS.txt'
    if any(p.exists() for p in (exe, html, sums)):
        raise FileExistsError('请使用新的输出目录')
    csc = Path(os.environ['SystemRoot']) / 'Microsoft.NET/Framework64/v4.0.30319/csc.exe'
    with tempfile.TemporaryDirectory(dir=out) as tmp:
        stage = Path(tmp)
        page = stage / html.name
        page.write_bytes(PAGE.read_bytes())
        subprocess.run([str(csc), '/nologo', '/target:winexe', '/platform:x64',
                        '/optimize+', '/debug-', '/codepage:65001', '/r:System.Windows.Forms.dll',
                        '/resource:' + page.name + ',page', '/out:' + exe.name,
                        str(ROOT / 'tools/windows/CaptionApp.cs')], cwd=stage, check=True)
        rows = []
        for path in (exe, html):
            artifact = stage / path.name
            rows.append(hashlib.sha256(artifact.read_bytes()).hexdigest() + '  ' + path.name)
            artifact.rename(path)
        sums.write_text('\n'.join(rows) + '\n', encoding='ascii', newline='\n')


if __name__ == '__main__':
    build(Path(sys.argv[1]).resolve())
