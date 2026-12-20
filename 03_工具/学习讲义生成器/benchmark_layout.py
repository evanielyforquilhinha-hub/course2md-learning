"""Offline synthetic layout benchmark, excluding transcription and model calls.

Compare hidden-cache refresh schedules using the current renderer and identical
records. The rendered HTML, Markdown, local math assets and screenshots must match.
"""
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
from time import perf_counter
from study import render, should_render_preview


def record(page, frame):
    unit = dict(id=f'page-{page:04}', course='synthetic', start=page-1,
                end=page, images=[dict(path=str(frame), t=page-1)], text=f'Page {page}')
    response = dict(title=f'Example {page}', overview='Study',
                    sections=[dict(heading='Step', paragraphs=[f'$x_{{{page}}}^2$'])],
                    exercise=dict(question='Evaluate', answer='Result'), uncertainties=[])
    return unit, response, {}


def measure(folder, records, every_page):
    folder.mkdir()
    start = perf_counter()
    snapshots = []
    for i in range(1, len(records) + 1):
        if every_page or should_render_preview(i, len(records), False):
            render(folder, records[:i], 'offline')
            snapshots.append(i)
    elapsed = perf_counter() - start
    hashes = {p.relative_to(folder): sha256(p.read_bytes()).digest()
              for p in folder.rglob('*') if p.is_file()}
    print(f'{len(snapshots)} layouts, {sum(snapshots)} page visits, {elapsed:.3f} s')
    return elapsed, hashes


if __name__ == '__main__':
    with TemporaryDirectory() as td:
        root = Path(td)
        frame = root / 'synthetic.jpg'
        frame.write_bytes(bytes(range(256)) * 64)  # 16 KiB per screenshot; I/O only.
        rows = [record(i, frame) for i in range(1, 87)]
        before, expected = measure(root / 'all', rows, True)
        after, actual = measure(root / 'checkpoints', rows, False)
        assert expected == actual, 'Final artifacts changed'
        print(f'{len(actual)} identical files, {before / after:.2f}x on this run')
    for n in (86, 860, 8600):
        work = sum(i for i in range(1, n + 1) if should_render_preview(i, n, False))
        print(f'{n} pages, calculated page visits only: {n * (n + 1) // 2} -> {work}')
