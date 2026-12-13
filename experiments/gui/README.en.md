# Six display studies

[日本語](README.md) · [Drawing and events](../../docs/design/gui.en.md)

The [runner](run.mjs) executes trusted local sources. Place the six checkouts below next to Cerune. Use Node.js 22.18 or newer, prepare the [browser host](../../examples/gui/README.en.md), and supply an audited [LiseOS](https://github.com/Cerune-Lang/LiseOS) ELF. Run from the Cerune root.

```sh
node experiments/gui/run.mjs .. /path/to/liseos.elf
```

| Directory | Input | Interaction |
| --- | --- | --- |
| stelle | world.ceru | Obtain the lantern, move south and check coordinates |
| Tarot | 78 cards from cards.ceru | Select the Magician and verify the reversed interpretation |
| Nerune | ReLU in semantic_ir.ceru | Probe a cell and vary bias in a Studio-style decision surface |
| Tint-St | Annotation parser in origins.ts | Navigate generated ASM to source spans. Height represents byte length |
| Cisa | cpu.ceru | Record the PC after each step in a temporary copy. Compare the remaining output with the original |
| LiseOS | ELF64 PT_LOAD entries | Inspect memory sizes, virtual addresses and permissions |

The offline test page leaves images and working sources in `target/gui-preview`. For LiseOS it inspects segment sizes and permissions in an audited ELF. LiseOS tests kernel boot separately.

[The Chapter 1 map](https://github.com/Cerune-Lang/stelle/pull/19) now ships in stelle itself. The replay tries a blocked path, retrieves the lantern, restores the bridge and finds the diary. It compares all 19 frames of drawing commands across HIR, MIR, SSA and VM.
