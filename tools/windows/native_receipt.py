"""An optional integrity handoff between a trusted build runner and Windows packaging.

This is not source-to-binary verification, a signature, or an attestation
issuer. The expected receipt digest must come from the approved isolated build
job rather than from the packager's native directory.
"""
import hashlib
import json
from pathlib import Path
import re

SCHEMA = 'course-native-build-receipt/v1'
TARGET = 'x86_64-pc-windows-msvc'
NAMES = ('course2md.exe', 'course2md-desktop.exe')
MAX_RECEIPT = 16 * 1024


def require_pin(value):
    if not isinstance(value, str) or not re.fullmatch(r'[a-fA-F0-9]{64}', value):
        raise ValueError('SHA-256 值必须为 64 位十六进制')
    return value.lower()


def sha(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def no_duplicate_keys(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError('构建记录里有重复字段')
        result[key] = value
    return result


def load_expected_artifacts(source_bundle, receipt_file, pinned_receipt):
    if all(v is None for v in (source_bundle, receipt_file, pinned_receipt)):
        return None
    if any(v is None for v in (source_bundle, receipt_file, pinned_receipt)):
        raise ValueError('请同时提供源码包、构建记录和可信构建记录的 SHA-256，三个参数不可缺少')
    pinned_receipt = require_pin(pinned_receipt)
    try:
        with Path(receipt_file).open('rb') as stream:
            data = stream.read(MAX_RECEIPT + 1)
    except OSError as error:
        raise ValueError('无法读取构建记录') from error
    if not data or len(data) > MAX_RECEIPT:
        raise ValueError('构建记录为空或超出大小限制')
    if hashlib.sha256(data).hexdigest() != pinned_receipt:
        raise ValueError('构建记录与预先取得的 SHA-256 不符')
    try:
        record = json.loads(data.decode('utf8'), object_pairs_hook=no_duplicate_keys)
    except (UnicodeDecodeError, json.JSONDecodeError) as error:
        raise ValueError('构建记录不是有效 UTF-8 JSON') from error
    if not isinstance(record, dict) or set(record) != {'schema','target','source_bundle_sha256','artifacts'} or record['schema'] != SCHEMA:
        raise ValueError('构建记录字段或版本不符')
    if record['target'] != TARGET:
        raise ValueError('构建记录必须标明目标 x86_64-pc-windows-msvc')
    expected_source = require_pin(record['source_bundle_sha256'])
    try:
        actual_source = sha(Path(source_bundle))
    except OSError as error:
        raise ValueError('无法读取预期的冻结源码包') from error
    if actual_source != expected_source:
        raise ValueError('冻结源码包与构建记录不符')
    artifacts = record['artifacts']
    if not isinstance(artifacts, dict) or set(artifacts) != set(NAMES):
        raise ValueError('构建记录必须含 CLI 与桌面 EXE 的两个 SHA-256')
    return {name: require_pin(artifacts[name]) for name in NAMES}


def verify_staged_artifacts(directory, expected):
    if expected is None:
        return
    for name in NAMES:
        if sha(directory/name) != expected[name]:
            raise ValueError('待打包 EXE 与构建记录不一致：'+name)
        check_build_paths(directory / name)


# Include previously cached dependencies built outside the current checkout.
# Only flag recognizable build and profile paths, not arbitrary drive letters.
_BUILD_PATH = re.compile(
    rb'(?<!http)(?<!htt)[a-z]:/+(?:users/+[^/\x00-\x1f]{1,128}/|'
    rb'(?:[^\x00-\x1f]{1,768}?/+)?(?:\.cargo|\.rustup|\.deps|target|'
    rb'course2md-custom|course2md-learning|\.course-native-build|\.course-native-project)/)',
    re.IGNORECASE,
)


def check_build_paths(path):
    """Check both narrow and UTF-16LE path strings without logging their contents."""
    tail = b''
    with path.open('rb') as stream:
        while block := stream.read(1024 * 1024):
            data = tail + block
            tail = data[-4096:]
            narrow = data.replace(b'\\', b'/')
            wide = b':\x00/\x00' in narrow and any(
                _BUILD_PATH.search(narrow[offset::2]) for offset in (0, 1)
            )
            if wide or _BUILD_PATH.search(narrow):
                raise ValueError('检测到本机构建路径，请重映射路径并清空旧构建缓存后重新编译：' + path.name)
