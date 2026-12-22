"""Build the Termux .deb, the tarball and checksums from the release binary.

Runs inside the build container: /in is this repository (read-only), /out receives
the packages and already holds the stripped `codex`, /work holds the prepared tree.
"""
import hashlib, json, os, pathlib, re, shutil, subprocess, tarfile

VERSION = "0.1"
CODEX_VERSION = "0.179.0"
REVISION = "1"
NAME = "modex"
PREFIX = "data/data/com.termux/files/usr"
REPO_URL = "https://github.com/ahmedgbx7-droid/modex"
TARGET = "armv7-linux-androideabi"

src = pathlib.Path("/in")
out = pathlib.Path("/out")
tree = pathlib.Path("/work/release/codex")
env = dict(os.environ, CARGO_HOME="/work/release/cargo", RUSTUP_TOOLCHAIN="1.100.0")


def run(*cmd, **kw):
    return subprocess.run(cmd, check=True, capture_output=True, text=True, **kw).stdout


def collect_licenses(dest):
    """Copy the license files of every crate linked into the CLI for this target."""
    ws = tree / "codex-rs"
    listed = run("cargo", "tree", "--locked", "--offline", "-p", "codex-cli", "--target", TARGET,
                 "-e", "normal", "--prefix", "none", "-f", "{p}", cwd=ws, env=env)
    linked = set()
    for line in listed.splitlines():
        m = re.match(r"(\S+) v(\S+)", line)
        if m:
            linked.add((m.group(1), m.group(2)))
    meta = json.loads(run("cargo", "metadata", "--locked", "--offline", "--format-version", "1",
                          "--filter-platform", TARGET, cwd=ws, env=env))
    members = set(meta["workspace_members"])
    wanted = re.compile(r"^(licen[cs]e|copying|copyright|notice|unlicense)", re.I)
    rows, bare = [], []
    for pkg in sorted(meta["packages"], key=lambda p: (p["name"], p["version"])):
        key = (pkg["name"], pkg["version"])
        if key not in linked or pkg["id"] in members:
            continue
        root = pathlib.Path(pkg["manifest_path"]).parent
        found = [f for f in root.rglob("*")
                 if f.is_file() and wanted.match(f.name) and f.suffix not in (".rs", ".py")
                 and len(f.relative_to(root).parts) <= 4]
        # Git workspaces keep the license at the checkout root, above the crate.
        if not found and "/git/checkouts/" in str(root):
            top = root
            while top.parent.parent.parent.name != "checkouts":
                top = top.parent
            found = [f for f in top.iterdir() if f.is_file() and wanted.match(f.name)]
            root = top
        for f in found:
            to = dest / f"{key[0]}-{key[1]}" / f.relative_to(root)
            to.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(f, to)
        if not found:
            bare.append(f"{key[0]} {key[1]}")
        origin = pkg["source"] or "vendored in the Codex source tree"
        rows.append(f"{key[0]}\t{key[1]}\t{pkg['license'] or 'see license file'}\t{origin.split('#')[0]}")
    (dest / "INDEX.tsv").write_text("crate\tversion\tlicense\tsource\n" + "\n".join(rows) + "\n")
    (dest / "NO-LICENSE-FILE.txt").write_text(
        "These crates ship no license file; INDEX.tsv gives the license each declares.\n"
        + "\n".join(bare) + "\n")
    print(f"licenses: {len(rows)} third-party crates, {len(bare)} without a license file")


def docs_into(doc):
    doc.mkdir(parents=True)
    # Modex is GPL-3.0; the Codex code in it stays under Apache-2.0.
    for name in ("LICENSE", "LICENSE-APACHE", "NOTICE"):
        shutil.copyfile(src / name, doc / name)
    shutil.copyfile(tree / "NOTICE", doc / "NOTICE.codex")
    shutil.copyfile(src / "build" / "PACKAGE-README.md", doc / "README.md")
    (doc / "patches").mkdir()
    for p in sorted((src / "patches").glob("[0-9][0-9]-*.patch")):
        (doc / "patches" / p.name).write_bytes(p.read_bytes().replace(b"\r\n", b"\n"))
    collect_licenses_to = doc / "third-party-licenses"
    collect_licenses_to.mkdir()
    collect_licenses(collect_licenses_to)


def normalize(root):
    for p in [root, *root.rglob("*")]:
        p.chmod(0o755 if p.is_dir() or p.name in ("codex", "modex", "install.sh") else 0o644)


def text(path, body):
    path.write_bytes(body.replace("\r\n", "\n").encode())


stage = pathlib.Path("/tmp/stage")
shutil.rmtree(stage, ignore_errors=True)
binary = out / "codex"

# Debian package
deb_root = stage / "deb"
bindir = deb_root / PREFIX / "bin"
bindir.mkdir(parents=True)
shutil.copyfile(binary, bindir / "modex")
doc = deb_root / PREFIX / "share" / "doc" / NAME
docs_into(doc)
control = deb_root / "DEBIAN" / "control"
control.parent.mkdir()
size_kb = sum(f.stat().st_size for f in (deb_root / "data").rglob("*") if f.is_file()) // 1024
deb_version = VERSION.replace("-", "~") + "-" + REVISION
text(control, f"""Package: {NAME}
Version: {deb_version}
Architecture: arm
Maintainer: ahmedgbx7-droid <ahmedgbx7-droid@users.noreply.github.com>
Installed-Size: {size_kb}
Depends: openssl, ca-certificates
Recommends: git, ripgrep, termux-api
Homepage: {REPO_URL}
Description: Modex, a modified OpenAI Codex CLI for 32-bit Termux
 Based on openai/codex {CODEX_VERSION}. Not an OpenAI release.
 There is no sandbox: approved commands can do anything Termux can.
""")
normalize(deb_root)
deb = out / f"{NAME}_{deb_version.replace('~', '-')}_arm.deb"
subprocess.run(["dpkg-deb", "--root-owner-group", "-Zxz", "--build", str(deb_root), str(deb)], check=True)

# Tarball
top = f"{NAME}-{VERSION}-{REVISION}"
tar_root = stage / "tar" / top
tar_root.mkdir(parents=True)
shutil.copyfile(binary, tar_root / "modex")
shutil.copytree(doc, tar_root, dirs_exist_ok=True)
text(tar_root / "install.sh", (src / "build" / "install.sh").read_text())
sums = hashlib.sha256((tar_root / "modex").read_bytes()).hexdigest()
text(tar_root / "SHA256SUMS", f"{sums}  modex\n")
normalize(tar_root)
tgz = out / f"{top}-arm.tar.gz"


def anon(info):
    info.uid = info.gid = 0
    info.uname = info.gname = ""
    return info


with tarfile.open(tgz, "w:gz") as tf:
    tf.add(tar_root, arcname=top, filter=anon)

lines = []
for f in (deb, tgz, binary):
    h = hashlib.sha256(f.read_bytes()).hexdigest()
    lines.append(f"{h}  {f.name}")
    print(f"{f.stat().st_size:>12}  {h}  {f.name}")
text(out / "SHA256SUMS", "\n".join(lines) + "\n")
print(run("dpkg-deb", "--info", str(deb)))
