# Total six stock movements

[日本語](README.md) · [Examples](../README.en.md) · [Call order and array storage](../../docs/design/inventory-paradigms.en.md)

Warehouses 11 and 12 both have a net change of zero. Which one shipped goods? Run the [loop](loop.ceru) from the repository root with the v0.14.0 development build.

```sh
cerune run examples/inventory/loop.ceru
```

When records exist, the last field of each [output line](expected/inventory.stdout) gives the count and net change. Warehouse 11 has no records, so it shows `None{}`. Warehouse 12 shows `Some{value: (2, 0)}`. In the [input](stock.ceru), it received two items in movement 3 and shipped two in movement 5.

Now follow the three changes for warehouse 10. Adding +4, −3 and +8 in order brings the total to 4, 1 and 9.

| File | What to follow |
| --- | --- |
| [loop.ceru](loop.ceru) | The `if` branch passes the current total to `stock::record(total, row.change)`. |
| [receiver.ceru](receiver.ceru) | Write the same call as `total.stock::record(row.change)`. |
| [fold.ceru](fold.ceru) | The `step` function passed to `fold` reads each row and returns the total for the next step. |
| [columns.ceru](columns.ceru) | When an ID matches, read the change at the same index in the other column. |
| [filter.ceru](filter.ceru) | After `filter` checks all six rows, the loop adds the three selected changes. |

Run the [five applications](Cerune.toml) on HIR, MIR, SSA and the VM. The [20 test runs](Cerune.test.toml) check for the same four lines of output.

```sh
cerune project test --manifest examples/inventory/Cerune.toml --tests examples/inventory/Cerune.test.toml --allow-read examples/inventory
```

The [map example](../inventory_map.ceru) updates totals as rows arrive. Its first output line `[10, 4, 12]` lists the warehouse IDs in order of first appearance.
