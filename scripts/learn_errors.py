"""Trace edits for the historical feature-vector experiments."""


def edits(word, typo):
    """Trace one minimum-cost alignment from intended spelling to input."""
    a, b = word.lower(), typo.lower()
    d = [list(range(len(b) + 1))]
    for i, x in enumerate(a, 1):
        row = [i]
        for j, y in enumerate(b, 1):
            cost = min(row[-1] + 1, d[-1][j] + 1, d[-1][j - 1] + (x != y))
            if i >= 2 and j >= 2 and a[i - 2:i] == b[j - 2:j][::-1]:
                cost = min(cost, d[i - 2][j - 2] + 1)
            row.append(cost)
        d.append(row)

    i, j = len(a), len(b)
    while i or j:
        if i and j and a[i - 1] == b[j - 1]:
            i, j = i - 1, j - 1
            continue
        if (i >= 2 and j >= 2 and a[i - 2:i] == b[j - 2:j][::-1]
                and d[i][j] == d[i - 2][j - 2] + 1):
            kind, x, y = "swap", 2, 2
        elif i and j and d[i][j] == d[i - 1][j - 1] + 1:
            kind, x, y = "replace", 1, 1
        elif i and d[i][j] == d[i - 1][j] + 1:
            kind, x, y = "omit", 1, 0
        else:
            kind, x, y = "insert", 0, 1
        yield kind, a[i - x:i], b[j - y:j]
        i, j = i - x, j - y
