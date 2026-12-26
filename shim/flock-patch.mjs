// Point flock.js at the addon cross-compiled for 32-bit Android.
import { readFileSync, writeFileSync } from 'node:fs';
const f = process.argv[2];
const mark = "    const { platform, arch } = process;\n";
const src = readFileSync(f, 'utf8');
if (!src.includes(mark)) throw new Error('flock.js layout changed');
writeFileSync(f, src.replace(mark, mark + "    if (platform === 'android' && arch === 'arm')\n        return (binding = createRequire(import.meta.url)('./android-arm/flock.node'));\n"));
