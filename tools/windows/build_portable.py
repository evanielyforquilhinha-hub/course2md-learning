"""Windows x64 private staging. Never package a user's writable installation whole."""
from pathlib import Path, PurePosixPath
import argparse
import hashlib
import os
import re
import shutil
import subprocess
import tempfile
import zipfile
import package_checks as checks
from native_receipt import load_expected_artifacts, verify_staged_artifacts

ROOT = Path(__file__).resolve().parents[2]
ENGINE = '01_软件/当前版'
STUDY = '03_工具/学习讲义生成器'
START = '启动课程学习助手.exe'
FOOTPRINT = ('01_软件/course2md/runtime/media/', '01_软件/course2md/runtime/llama/',
             '03_工具/runtime/python/', '03_工具/runtime/node/', '许可与来源/')
REQUIRED = ('01_软件/course2md/runtime/media/ffmpeg.exe',
            '01_软件/course2md/runtime/media/ffprobe.exe',
            '01_软件/course2md/runtime/media/yt-dlp.exe',
            '01_软件/course2md/runtime/llama/llama-server.exe',
            '03_工具/runtime/python/python.exe','03_工具/runtime/node/node.exe',
            '许可与来源/来源说明.md')
def digest(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()

def entry_exists(path):
    # Broken links are still occupied destination entries.
    try:
        path.lstat()
        return True
    except FileNotFoundError:
        return False

def publish_windows(bundle, out):
    # On Windows rename refuses to replace existing files. Stage both together
    # on the destination volume and expose the archive only after its checksum.
    # Two filenames are not a transaction; a force kill can leave a checksum
    # without an archive, which a later run treats as occupied, not as disposable.
    sidecar = out.with_suffix('.zip.sha256')
    sha = digest(bundle)
    staged_stamp = bundle.with_suffix('.zip.sha256')
    with staged_stamp.open('x', encoding='utf8', newline='\n') as stream:
        stream.write(sha+'  '+out.name+'\n')
    own_stamp = staged_stamp.lstat()
    staged_stamp.rename(sidecar)
    try:
        bundle.rename(out)
    except BaseException as failure:
        # Never touch an older or concurrently substituted checksum.
        try:
            if os.path.samestat(own_stamp, sidecar.lstat()):
                sidecar.unlink()
        except FileNotFoundError:
            pass
        except OSError:
            raise RuntimeError('未输出 ZIP；本次校验文件未能清理，请使用新的输出文件名') from failure
        raise
    return sha

def build(args):
    if os.name != 'nt':
        raise ValueError('此打包入口仅在 Windows 运行')
    native, runtime = args.native.resolve(), args.runtime.resolve()
    out = args.out.parent.resolve() / args.out.name
    if (out.suffix.lower() != '.zip' or entry_exists(out) or
            entry_exists(out.with_suffix('.zip.sha256'))):
        raise ValueError('ZIP 或对应校验文件已存在，请为本次测试选择未使用的 .zip 文件名')
    native_digests = load_expected_artifacts(
        getattr(args, 'release_source_bundle', None),
        getattr(args, 'native_build_receipt', None),
        getattr(args, 'expected_receipt_sha256', None))
    manifest = ROOT / 'tools/windows/runtime.lock'
    runtime_files = {}
    for line in manifest.read_text(encoding='utf8').splitlines():
        expected, rel = line.split('  ',1)
        key = PurePosixPath(rel)
        if (not re.fullmatch('[a-f0-9]{64}', expected) or not rel.startswith(FOOTPRINT)
                or any(c in rel for c in '\\:') or '..' in key.parts or rel in runtime_files
                or rel != key.as_posix() or key.is_absolute()):
            raise ValueError('不安全的运行库清单: '+rel)
        runtime_files[rel] = expected
    if not set(REQUIRED).issubset(runtime_files):
        raise ValueError('清单缺少必需运行库或许可')
    checks.require_ssl_pair(runtime_files)
    out.parent.mkdir(parents=True,exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='course-stage-',dir=out.parent) as temp:
        stage = Path(temp)/'Course2MD'
        def put(src, rel, expected=None):
            file = stage/rel
            if not src.is_file() or src.is_symlink() or file.exists():
                raise ValueError('资源缺失、重复或为链接：'+rel)
            file.parent.mkdir(exist_ok=True,parents=True)
            shutil.copyfile(src,file)
            if expected and digest(file) != expected:
                raise ValueError('运行库校验失败：'+rel)
        put(checks.LICENSE_SOURCE, checks.NOTICE, checks.LICENSE_SHA)
        for rel, expected in runtime_files.items():
            put(runtime/rel, rel, expected)
        for name in ('course2md.exe','course2md-desktop.exe','LICENSE','LICENSE-lucide-icons',
                     'LICENSE-material-icons','design-licenses/simple-icons.txt','design-licenses/nord.txt',
                     'design-licenses/tokyo-night.txt','design-licenses/catppuccin.txt'):
            put(native/name, ENGINE+'/'+name)
        verify_staged_artifacts(stage/ENGINE, native_digests)
        if getattr(args, 'require_long_path_engine', False):
            from release_path_gate import require_long_path_aware
            require_long_path_aware(stage/ENGINE/'course2md.exe')
        for rel in ('LICENSE','NOTICE.md','THIRD_PARTY_NOTICES.md','03_工具/项目管理/storage.py'):
            put(ROOT/rel,rel)
        for name in ('study.py','math_render.py','math-render.cjs','prompt43.txt','task.txt'):
            put(ROOT/STUDY/name,STUDY+'/'+name)
        katex = ROOT/STUDY/'vendor/katex'
        for name in ('LICENSE','package.json','provenance.json','dist/katex.js','dist/katex.min.css'):
            put(katex/name,STUDY+'/vendor/katex/'+name)
        for font in (katex/'dist/fonts').iterdir():
            if re.fullmatch(r'KaTeX_[A-Za-z0-9]+-[A-Za-z]+\.(ttf|woff|woff2)',font.name):
                put(font, font.relative_to(ROOT).as_posix())
        if len(list((stage/STUDY/'vendor/katex/dist/fonts').glob('*.woff2'))) != 20:
            raise ValueError('KaTeX 资源不完整')
        put(ROOT/'tools/windows/QUICKSTART.txt','使用说明.txt')
        csc = Path(os.environ['SystemRoot'])/'Microsoft.NET/Framework64/v4.0.30319/csc.exe'
        subprocess.run([str(csc), '/nologo','/target:winexe','/platform:x64','/optimize+',
            '/codepage:65001','/r:System.Web.Extensions.dll','/r:System.Windows.Forms.dll',
            '/out:'+str(stage/START),str(ROOT/'tools/windows/PortableLauncher.cs')],check=True)
        files = sorted(f for f in stage.rglob('*') if f.is_file())
        (stage/'SHA256SUMS.txt').write_text(''.join(digest(f)+'  '+f.relative_to(stage).as_posix()+'\n'
            for f in files),encoding='utf8')
        bundle = Path(temp)/'test.zip'
        with zipfile.ZipFile(bundle, 'x', compression=zipfile.ZIP_DEFLATED,compresslevel=1) as z:
            for f in [stage/START,stage/'使用说明.txt',stage/'SHA256SUMS.txt']+files:
                rel=f.relative_to(stage).as_posix()
                if rel not in z.NameToInfo:
                    z.write(f,rel)
        with zipfile.ZipFile(bundle) as z:
            checks.audit(z, runtime_files)
        sha = publish_windows(bundle, out)
        print(out, out.stat().st_size, sha, flush=True)
if __name__ == '__main__':
    cli = argparse.ArgumentParser(description=__doc__)
    for arg in ('native','runtime','out'):
        cli.add_argument('--'+arg, type=Path, required=True)
    cli.add_argument('--require-long-path-engine', action='store_true',
        help='require the embedded CLI long-path opt-in; does not sign or certify a release')
    cli.add_argument('--release-source-bundle', type=Path,
        help='exact frozen source archive used by the approved build job')
    cli.add_argument('--native-build-receipt', type=Path,
        help='JSON receipt delivered by the approved Windows build job')
    cli.add_argument('--expected-receipt-sha256',
        help='receipt digest from a separately trusted build handoff; not a signature')
    build(cli.parse_args())
