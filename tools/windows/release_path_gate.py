"""One narrow release preflight: check the CLI's embedded long-path manifest.

Read PE resources as data; never start the staged CLI. This says nothing about
the local registry, toolchain identity, signing, publisher or dynamic behavior.
"""
import ctypes as ct
from ctypes import wintypes as w
import os
from pathlib import Path
import xml.etree.ElementTree as xml

ASM_V1 = 'urn:schemas-microsoft-com:asm.v1'
ASM_V3 = 'urn:schemas-microsoft-com:asm.v3'
SETTINGS = 'http://schemas.microsoft.com/SMI/2016/WindowsSettings'
ELEMENT = f'{{{ASM_V3}}}application/{{{ASM_V3}}}windowsSettings/{{{SETTINGS}}}longPathAware'
RT_MANIFEST = 24
CREATEPROCESS_MANIFEST_RESOURCE_ID = 1
LOAD_LIBRARY_AS_DATAFILE = 2


def read_manifest(exe):
    if os.name != 'nt':
        raise OSError('需要 Windows 读取 EXE 资源')
    exe = Path(exe).resolve(strict=True)
    api = ct.WinDLL('kernel32', use_last_error=True)
    pointer = ct.c_void_p

    def decl(name, restype, *argtypes):
        func = getattr(api, name)
        func.restype, func.argtypes = restype, argtypes
        return func

    load_file = decl('LoadLibraryExW', pointer, ct.c_wchar_p, pointer, w.DWORD)
    release = decl('FreeLibrary', w.BOOL, pointer)
    find = decl('FindResourceW', pointer, pointer, pointer, pointer)
    size_of = decl('SizeofResource', w.DWORD, pointer, pointer)
    load = decl('LoadResource', pointer, pointer, pointer)
    lock = decl('LockResource', pointer, pointer)
    handle = load_file(str(exe), None, LOAD_LIBRARY_AS_DATAFILE)
    if not handle:
        raise ct.WinError(ct.get_last_error())
    try:
        ref = find(handle, CREATEPROCESS_MANIFEST_RESOURCE_ID, RT_MANIFEST)
        if not ref:
            return None
        count = size_of(handle, ref)
        if not 0 < count <= 256 * 1024:
            raise ValueError('EXE 清单大小无效')
        mapped = load(handle, ref)
        address = lock(mapped) if mapped else None
        if not address:
            raise ValueError('无法读取 EXE 清单')
        return ct.string_at(address, count)
    finally:
        release(handle)


def require_long_path_aware(exe):
    try:
        data = read_manifest(exe)
        root = xml.fromstring(data) if data else None
        values = root.findall(ELEMENT) if root is not None and root.tag == f'{{{ASM_V1}}}assembly' else []
    except (ValueError, OSError, xml.ParseError) as error:
        raise ValueError('不能核对 Windows CLI 的 longPathAware 清单') from error
    if len(values) != 1 or (values[0].text or '').strip() != 'true':
        raise ValueError('Windows CLI 不含有效的 longPathAware=true；不能作为正式构建候选')
