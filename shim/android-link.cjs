// Android forbids hard links (EACCES). Fall back to: copy aside, refuse to clobber, rename into place.
const fs = require('node:fs');
const { syncBuiltinESMExports } = require('node:module');
const { randomBytes } = require('node:crypto');
const exists = (to) => Object.assign(new Error(`EEXIST: file already exists, link -> '${to}'`), { code: 'EEXIST', syscall: 'link' });
const tmpFor = (to) => `${to}.${randomBytes(6).toString('hex')}.lnk`;
const realLink = fs.promises.link, realLinkSync = fs.linkSync;
fs.promises.link = async (from, to) => {
  try { return await realLink(from, to); } catch (e) { if (e.code !== 'EACCES' && e.code !== 'EPERM') throw e; }
  const tmp = tmpFor(to);
  await fs.promises.copyFile(from, tmp);
  try {
    if (await fs.promises.lstat(to).then(() => true, (e) => { if (e.code === 'ENOENT') return false; throw e; })) throw exists(to);
    await fs.promises.rename(tmp, to);
  } finally { await fs.promises.rm(tmp, { force: true }); }
};
fs.linkSync = (from, to) => {
  try { return realLinkSync(from, to); } catch (e) { if (e.code !== 'EACCES' && e.code !== 'EPERM') throw e; }
  const tmp = tmpFor(to);
  fs.copyFileSync(from, tmp);
  try {
    if (fs.existsSync(to)) throw exists(to);
    fs.renameSync(tmp, to);
  } finally { fs.rmSync(tmp, { force: true }); }
};
syncBuiltinESMExports();
