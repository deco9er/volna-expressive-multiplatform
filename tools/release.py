"""Prepare matching binaries and a source snapshot. Sign locally, publish a complete draft."""
import argparse, base64, hashlib, json, os, re, shutil, subprocess, tomllib, zipfile
import urllib.request, urllib.parse
from pathlib import Path
from xml.etree import ElementTree
from cryptography.hazmat.primitives import hashes,serialization
from cryptography.hazmat.primitives.asymmetric import padding
from cryptography.hazmat.primitives.serialization.pkcs12 import load_key_and_certificates

REPO="deco9er/volna-expressive-multiplatform"
API="https://api.github.com/repos/"+REPO
ROOT=Path(__file__).resolve().parents[1]
os.chdir(ROOT)

def git(*args):
    return subprocess.check_output(["git",*args],text=True,encoding="utf-8").strip()

def require(cond, reason):
    if not cond: raise SystemExit(reason)

def publish(tag,commit,notes,files):
    require(git("ls-remote","https://github.com/"+REPO+".git","refs/heads/main").split()[0]==commit,"Push main first")
    token=os.environ.get("GH_TOKEN")
    if not token:
        cred=subprocess.check_output(["git","credential","fill"],input="protocol=https\nhost=github.com\nusername=deco9er\n\n",text=True)
        token=next(s[9:] for s in cred.splitlines() if s.startswith("password="))
    def request(url,method="GET",body=None):
        data=body if isinstance(body,bytes) else json.dumps(body).encode() if body else None
        headers={"Authorization":"Bearer "+token,"User-Agent":"Volna-Expensive-release",
                 "Content-Type":"application/octet-stream" if isinstance(body,bytes) else "application/json"}
        with urllib.request.urlopen(urllib.request.Request(url,data=data,headers=headers,method=method),timeout=180) as r:
            return json.load(r)
    releases=request(API+"/releases?per_page=100")
    existing=next((x for x in releases if x["tag_name"]==tag),None)
    require(not existing or existing["draft"],"Already released. Increment both versions.")
    for r in releases:
        if not r["draft"] and not r["prerelease"] and re.fullmatch(r"v\d+\.\d+\.\d+",r["tag_name"]):
            require(tuple(map(int,tag[1:].split(".")))>tuple(map(int,r["tag_name"][1:].split("."))),"A newer release exists")
    meta=dict(tag_name=tag,target_commitish=commit,name="Волна Expensive "+tag[1:],body=notes,draft=True,prerelease=False)
    if existing:
        require(existing["target_commitish"]==commit,"Draft points at another commit")
        draft=request(API+"/releases/"+str(existing["id"]),"PATCH",meta)
    else:
        draft=request(API+"/releases","POST",meta)
    ident=str(draft["id"])
    upload="https://uploads.github.com/repos/"+REPO+"/releases/"+ident+"/assets?name="
    for file in files:
        data=file.read_bytes()
        asset=next((a for a in draft["assets"] if a["name"]==file.name),None)
        if not asset: asset=request(upload+urllib.parse.quote(file.name),"POST",data)
        require(asset.get("digest")=="sha256:"+hashlib.sha256(data).hexdigest() and asset["size"]==len(data),"GitHub digest mismatch "+file.name)
        print("Verified",file.name)
    result=request(API+"/releases/"+ident,"PATCH",dict(draft=False,make_latest="true"))
    print(result["html_url"])

def main():
    parser=argparse.ArgumentParser()
    for arg in ["exe","apk","output"]: parser.add_argument(arg,type=Path)
    parser.add_argument("--publish",action="store_true")
    parser.add_argument("--linux",type=Path)
    a=parser.parse_args()
    require(not git("status","--porcelain"),"Working tree is not clean")
    commit=git("rev-parse","HEAD")
    versions=[tomllib.loads(Path(folder,"Cargo.toml").read_text(encoding="utf-8"))["package"]["version"] for folder in ("windows","android")]
    version=versions[0]
    require(versions[1]==version and re.fullmatch(r"\d+\.\d+\.\d+",version),"Version mismatch")
    manifest=ElementTree.parse("android/AndroidManifest.xml").getroot()
    ns="{http://schemas.android.com/apk/res/android}"
    major,minor,patch=map(int,version.split("."))
    code=major*10000+minor*100+patch
    package="io.github.spolzermod.yamusicrs.expressive.release"
    require(minor<100 and patch<100 and manifest.get(ns+"versionName")==version and manifest.get(ns+"versionCode")==str(code) and manifest.get("package")==package,"Check Android version and package")
    notes=Path("releases",version+".md").read_text(encoding="utf-8").strip()
    require(notes and "<!--" not in notes,"Missing or invalid notes")
    tools=Path(os.environ["ANDROID_HOME"],"build-tools","35.0.0")
    apk_info=subprocess.check_output([tools/"aapt2.exe","dump","badging",a.apk]).decode(errors="replace")
    require("package: name='"+package+"' versionCode='"+str(code)+"' versionName='"+version+"'" in apk_info and "native-code: 'arm64-v8a'" in apk_info,"Wrong APK")
    store=Path(os.environ.get("ANDROID_USER_HOME") or Path.home()/".android")/"debug.keystore"
    key,cert,_=load_key_and_certificates(store.read_bytes(),b"android")
    public=key.public_key().public_bytes(serialization.Encoding.DER,serialization.PublicFormat.PKCS1)
    require(public==Path("signing/update-public.der").read_bytes(),"Wrong signing key")
    check=subprocess.check_output([str(tools/"apksigner.bat"),"verify","--print-certs",str(a.apk)]).decode(errors="replace")
    require(cert.fingerprint(hashes.SHA256()).hex() in check,"Wrong APK signer")
    a.output.mkdir(parents=True,exist_ok=True)
    exe,apk,src=[a.output/name for name in ("Volna-Expensive.exe","Volna-Expensive.apk","Volna-Expensive-sources.zip")]
    shutil.copyfile(a.exe,exe)
    shutil.copyfile(a.apk,apk)
    git("archive","--format=zip","--prefix=Volna-Expensive/","-o",str(src),commit)
    with zipfile.ZipFile(src) as z:
        require(z.testzip() is None and not any(n.lower().endswith((".keystore",".key",".pfx",".jks",".p12")) for n in z.namelist()),"Check source archive")
    digest=hashlib.sha256(exe.read_bytes()).hexdigest()
    message=f"{exe.name}\n{version}\n{digest}".encode()
    sig=key.sign(message,padding.PKCS1v15(),hashes.SHA256())
    key.public_key().verify(sig,message,padding.PKCS1v15(),hashes.SHA256())
    body=notes+"\n\n<!-- windows-rsa-sha256:"+base64.b64encode(sig).decode()+" -->"
    (a.output/"release.md").write_text(body,encoding="utf-8")
    print("Release prepared",version,commit)
    files=[exe,apk,src]
    if a.linux:
        import tarfile
        with tarfile.open(a.linux) as archive:
            binary=archive.extractfile("volna-expensive")
            require(binary and binary.read(20).startswith(b"\x7fELF\x02\x01"),"Wrong Linux binary")
        linux=a.output/"Volna-Expensive-linux-x86_64.tar.gz"
        shutil.copyfile(a.linux,linux)
        files.append(linux)
    checksums=a.output/"SHA256SUMS"
    checksums.write_bytes("".join(f"{hashlib.sha256(f.read_bytes()).hexdigest()}  {f.name}\n" for f in files).encode())
    signed=a.output/"SHA256SUMS.sig"
    signed.write_bytes(key.sign(checksums.read_bytes(),padding.PKCS1v15(),hashes.SHA256()))
    key.public_key().verify(signed.read_bytes(),checksums.read_bytes(),padding.PKCS1v15(),hashes.SHA256())
    if a.publish: publish("v"+version,commit,body,(*files,checksums,signed))

if __name__=="__main__": main()
