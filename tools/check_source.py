"""Package only an isolated, reviewed source directory. Python 3.11+."""
from pathlib import Path
import sys, re, zipfile, hashlib, io
root=Path(__file__).resolve().parents[1]
allowed=set('crates docs extension i18n .github notices art tools upstream vendor'.split())
files=set('ARCHITECTURE.md ATTRIBUTION.md AUDIT.md Cargo.lock Cargo.toml CONTRIBUTING.md DEPENDENCIES.tsv LICENSE NOTICE-REVIEW.md VULNERABILITIES.md NOTICE.md README.md SECURITY.md rust-toolchain.toml .gitignore .gitattributes'.split())
bad=re.compile(r'(?i)(^|/)(?:\.env(?:\..*)?|[^/]*-signer\.txt|downloads\.json.*|ranges-.*\.json|ipc\.json|id_(?:rsa|ed25519)|cookies\.txt|\.git|target|node_modules|__pycache__)(?:$|/)|\.(?:pfx|pem|key|p12|exe|dll|msi|dmp|freview|sqlite3?|log|bak|db|7z|rar|torrent)$')
personal=Path.home().name
signatures=[rb'-----BEGIN (?:[A-Z0-9 ]+ )?PRIVATE KEY',rb'<(?:P|Q|DP|DQ|InverseQ|D)>[a-zA-Z0-9+/=]{30,}',rb'gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{40,}|AKIA[A-Z0-9]{16}|AIza[\w-]{35}|sk-(?:proj-)?[a-zA-Z0-9_-]{36,}',rb'https?://[^\s/:]{2,64}:[^\s/@]{5,64}@']
def inspect(name,data):
    if bad.search(name) or data.startswith(b'MZ'): raise ValueError(name)
    if name.endswith('.zip'):
        if name!='crates/tools/tests/fixtures/MisterDownloadManager-9.9.9-x64.zip':raise ValueError(name)
        with zipfile.ZipFile(io.BytesIO(data)) as fixture:
            if sorted(fixture.read(x) for x in fixture.namelist())!=[b'licence',b'new program']:raise ValueError(name)
    # The intentional repository URL includes the owner's GitHub handle.
    public=b'Aaromal-Kalvium/jetril-download-manager'
    scanned=data.replace(public,b'REPO')
    if len(personal)>5 and any(personal.lower().encode(enc) in scanned.lower() for enc in ['utf8','utf-16le']):raise ValueError(name)
    if name=='crates/tools/src/proc.rs':
        for sample in [b'u%40me:p%3Ass',b'me:secret']:
            data=data.replace(b'http://'+sample+b'@127.0.0.1:10808/',b'local-proxy-test')
    if name=='vendor/hyper-util/src/client/proxy/matcher.rs':
        # Upstream documentation and proxy authentication unit test fixtures.
        for sample in [b'https://' + b'Aladdin:opensesame@localhost:8887', b'http://' + b'Aladdin:opensesame@y.ep']:
            data=data.replace(sample,b'proxy-example')
    for i,pattern in enumerate(signatures):
        if re.search(pattern,data):raise ValueError((name,i))
def verify():
    for p in sorted(root.rglob('*')):
        name=p.relative_to(root).as_posix()
        if name.split("/")[0] in {".git","target"}:continue
        if p.is_symlink() or getattr(p,'is_junction',lambda:False)():raise ValueError(name)
        if not p.is_file() or name.startswith("target/"):continue
        if name not in files and name.split('/')[0] not in allowed:raise ValueError(name)
        data=p.read_bytes()
        inspect(name,data)
        yield name,hashlib.sha256(data).hexdigest()
if __name__=='__main__':
    entries=dict(verify())
    print('Scanned',len(entries),'files')
    if '--pack' in sys.argv:
        archive=root.with_name(root.name+'-Reviewed.zip')
        with zipfile.ZipFile(archive,'x',compression=zipfile.ZIP_DEFLATED) as z:
            for name in entries:z.write(root/name,root.name+'/'+name)
        with zipfile.ZipFile(archive) as z:
            assert len(z.namelist())==len(entries)
            for name,digest in entries.items():
                if hashlib.sha256(z.read(root.name+'/'+name)).hexdigest()!=digest:raise ValueError(name)
        digest=hashlib.sha256(archive.read_bytes()).hexdigest()
        archive.with_suffix('.zip.sha256').write_text(digest+'  '+archive.name+'\n')
        print(digest)
