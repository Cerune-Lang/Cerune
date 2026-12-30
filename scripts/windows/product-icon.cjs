'use strict';
// Maintainers regenerate the checked-in resource only when the SVG changes.
const fs = require('node:fs');
const path = require('node:path');
const sharp = require(require.resolve('sharp', {paths: [path.resolve(__dirname, '../../target/icon-tools')]}));

async function main() {
    const svg = path.resolve(__dirname, '../../docs/images/assets/favicon.svg');
    const sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256];
    const dir = Buffer.alloc(6 + 16 * sizes.length);
    dir.writeUInt16LE(1, 2); // ICONDIR
    dir.writeUInt16LE(sizes.length, 4);
    let pos = dir.length;
    const images = [];
    for (const [i, size] of sizes.entries()) {
        const png = await sharp(svg).resize(size, size).ensureAlpha().png().toBuffer();
        const entry = 6 + 16 * i;
        dir[entry] = dir[entry + 1] = size % 256;
        dir.writeUInt16LE(1, entry + 4);
        dir.writeUInt16LE(32, entry + 6);
        dir.writeUInt32LE(png.length, entry + 8);
        dir.writeUInt32LE(pos, entry + 12);
        pos += png.length;
        images.push(png);
    }
    fs.writeFileSync(path.join(__dirname, 'cerune.ico'), Buffer.concat([dir, ...images]));
}

main().catch(error => { console.error(error); process.exitCode = 1; });
