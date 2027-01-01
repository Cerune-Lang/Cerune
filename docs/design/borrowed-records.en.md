# Borrowing a named record

[日本語](borrowed-records.ja.md) · [Borrowing an array range](slice-parameters.en.md) · [Hash tables](collection-hash.en.md)

**v0.14.0 development build** A `Batch<T>` groups a name with an array of readings. Copying the whole array to check its length or its first value can cost much more than the read itself. Write `borrow` both in the parameter list and at the call site to read the caller's array for the duration of the call.

## Parameters and results

The [measurement example](../../examples/borrowed_record.ceru) uses three functions.

```cerune
type Batch<T> {
    name: string,
    readings: [T],
}

type Report<T> {
    batch: Batch<T>,
}

fn first<T>(borrow batch: Batch<T>) -> T {
    return batch.readings[0];
}

fn count<T>(borrow report: Report<T>) -> i64 {
    return array_len(report.batch.readings);
}

fn snapshot<T>(borrow batch: Batch<T>) -> Batch<T> {
    return batch;
}
```

| Call | What the function reads | Result |
| --- | --- | --- |
| `count(borrow report)` | The length of the array inside the report | Number of readings |
| `first(borrow report.batch)` | The first reading of the selected batch | Value of the first element |
| `snapshot(borrow report.batch)` | The name and all the readings of that batch | An independent record with its own array |

If `report.batch` has type `Batch<i64>`, Cerune infers `i64` for `T` in `first`. The callee can pass `borrow batch.readings` to another function that reads an array. Returning the record or saving it in another variable copies its dynamic arrays according to the usual rules for passing values.

## Values you can borrow

- Declare a [named product type](product-types.en.md) with `type`. Parameters can use a type such as `Batch<T>` or an alias such as `type Readings = Batch<i64>;`. When the caller chooses the record type, declare [`T: Record`](generic-functions.en.md#borrowed-records-and-required-operations) and use `borrow batch: T`.
- At the call site, use a local variable, a parameter or a chain of fields starting from either. For an array element, first take its value with `row: = rows[i];` and pass `borrow row`. That initial binding copies the value.
- Borrowed values are read-only. Once the call finishes, the caller can assign another value to its `mut` variable. A deferred call saves arguments for later, so use a function that takes its arguments by value with `defer`.
- `borrow readings: [T]` accepts a [slice](slice-parameters.en.md). You can select part of an array. Use `array_copy(readings)` to keep that range after the call.

## Where a copy occurs

```sh
cerune run examples/borrowed_record.ceru
cerune run-vm examples/borrowed_record.ceru
```

```text
2
12
9
{name: "morning", readings: [12, 17]}
```

The first two lines give the count and first reading for the morning. After the caller replaces the report with the evening batch `[9]`, `first` returns `9`. The final line shows the morning readings that `snapshot` saved.

With `cerune run-vm examples/borrowed_record.ceru --array-heap-limit 16`, the two morning `i64` values use all 16 bytes. The program prints the count and the first reading, then stops with `allocation-limit-exceeded` at `batch` in `return batch;` when the copy needs storage. A limit of 40 bytes accommodates the 16 original bytes, 16 saved bytes and 8 bytes for the replacement just before assignment.

Use `cerune emit-ir examples/borrowed_record.ceru` to see one parameter per record and the location of each borrow. Loading a saved program also checks [how parameters correspond to the source](owned-routes.en.md#borrow-a-named-record).
