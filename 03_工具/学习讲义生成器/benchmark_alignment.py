"""Compare the previous full scan with indexed alignment on synthetic timestamps."""
from statistics import median
from time import perf_counter
from study import align_speech


def scan(times, end, speech):
    return [[e for e in speech if e['end'] > a and e['start'] < b]
            for a, b in zip(times, times[1:] + [end])]


def measure(fn, args, repeats):
    samples = []
    for _ in range(repeats):
        start = perf_counter()
        result = fn(*args)
        samples.append(perf_counter() - start)
    return median(samples), result


if __name__ == '__main__':
    for scale in (1, 10, 100):
        count = 86 * scale
        times = list(range(0, count * 10, 10))
        speech = [dict(start=t, end=t+3) for t in range(0, 10*count, 2)]
        args = times, count * 10, speech
        old, expected = measure(scan, args, 3)
        new, actual = measure(align_speech, args, 7)
        assert actual == expected
        print(f'{count} pages / {len(speech)} events: {old:.6f}s -> {new:.6f}s ({old/new:.1f}x), identical', flush=True)
