"""Maintainer checks for the Windows private staging package; never runs its contents."""
import hashlib
from pathlib import Path, PurePosixPath
import re
import stat
import zipfile

HERE = Path(__file__).resolve().parent
LICENSE_SOURCE = HERE / 'notices/LICENSE-openssl-3.5.9.txt'
NOTICE = '许可与来源/LICENSE-openssl-3.5.9.txt'
LICENSE_SHA = '7d5450cb2d142651b8afa315b5f238efc805dad827d91ba367d8516bc9d49e7a'
# Specific to the reviewed 3.14.8 embeddable x64 archive. Review before replacing either DLL.
PYTHON_SSL = {
    '03_工具/runtime/python/libcrypto-3.dll': '75495fe0e079ab00d49be740d3c710a0b94e3f74f9648cb7cc9f768fc7f52319',
    '03_工具/runtime/python/libssl-3.dll': '8957182a9c385bfd9f3f790921de2ddc614cf91f99edbed4e9e5446a46504e32',
}
ESSENTIAL = {'启动课程学习助手.exe','使用说明.txt',
             '01_软件/当前版/course2md-desktop.exe','01_软件/当前版/course2md.exe',
             '01_软件/course2md/runtime/media/ffmpeg.exe',
             '01_软件/course2md/runtime/media/ffprobe.exe'}
PRIVATE = ('04_配置','05_课程资料','06_学习讲义','07_模型与缓存','settings.json',
           '.env','__pycache__','tokens.json','cookies.txt','.gguf','.safetensors')

def digest(stream):
    return hashlib.file_digest(stream,'sha256').hexdigest()

def require_ssl_pair(items):
    if any(items.get(rel) != sha for rel,sha in PYTHON_SSL.items()):
        raise ValueError('OpenSSL 3.5.9 组件缺失或变更，请复核运行库版本及许可')

def hashes(raw):
    result = {}
    for row in raw.decode('utf8').splitlines():
        sha,sep,name = row.partition('  ')
        if not sep or not name or not re.fullmatch('[a-f0-9]{64}',sha) or name in result:
            raise ValueError('无效或重复的校验清单条目')
        result[name] = sha
    return result

def check_names(entries):
    names,seen = set(),set()
    for item in entries:
        name = item.filename
        parts = PurePosixPath(name)
        if (not name or name != item.orig_filename or name != parts.as_posix() or
                parts.is_absolute() or item.is_dir() or stat.S_ISLNK(item.external_attr>>16)
                or '\\' in name or ':' in name or '..' in parts.parts
                or any(part.endswith((' ','.')) for part in parts.parts)
                or any(ord(c)<32 for c in name)):
            raise ValueError('不支持的文件名或链接: '+name)
        if name.casefold() in seen:
            raise ValueError('存在重复的 Windows 文件名: '+name)
        if any(fragment in name.casefold() for fragment in PRIVATE):
            raise ValueError('发现配置、个人资料或模型文件: '+name)
        seen.add(name.casefold())
        names.add(name)
    return names

def audit(z, runtime):
    names = check_names(z.infolist())
    if 'SHA256SUMS.txt' not in names or z.getinfo('SHA256SUMS.txt').file_size > 2*1024*1024:
        raise ValueError('缺失校验清单或清单过大')
    manifest = hashes(z.read('SHA256SUMS.txt'))
    if set(manifest) != names-{'SHA256SUMS.txt'}:
        raise ValueError('文件与校验清单不一致')
    if not ESSENTIAL <= names or any(not z.getinfo(name).file_size for name in ESSENTIAL):
        raise ValueError('缺少有效的启动入口、主程序、说明或媒体工具')
    require_ssl_pair(manifest)
    if manifest.get(NOTICE) != LICENSE_SHA:
        raise ValueError('OpenSSL 3.5.9 的随包许可缺失或不匹配')
    if any(manifest.get(name) != value for name,value in runtime.items()):
        raise ValueError('随包组件不符合 runtime.lock')
    for name,expected in manifest.items():
        with z.open(name) as stream:
            if digest(stream) != expected:
                raise ValueError('文件校验失败：'+name)
    return len(manifest)

def inspect_zip(path, runtime=None):
    if runtime is None:
        runtime = hashes((HERE/'runtime.lock').read_bytes())
    stamp = path.with_suffix('.zip.sha256').read_text(encoding='utf8').split()
    with path.open('rb') as stream:
        if not stamp or digest(stream) != stamp[0]:
            raise ValueError('外部 SHA-256 校验不符')
        stream.seek(0)
        with zipfile.ZipFile(stream) as z:
            return audit(z,runtime)
