"""Recover the maintainer's credentials into a new private directory outside the checkout."""
from cryptography.fernet import Fernet
import io,sys,zipfile
from pathlib import Path
if len(sys.argv)!=3:
    raise SystemExit("python signing/restore.py PATH_TO_RECOVERY_KEY NEW_PRIVATE_DIRECTORY")
base=Path(__file__).resolve().parent
target=Path(sys.argv[2]).resolve()
if target.is_relative_to(base.parent):
    raise SystemExit("Choose a destination outside the repository")
cipher=Fernet(Path(sys.argv[1]).read_bytes().strip())
data=cipher.decrypt((base/'volna-build.zip.fernet').read_bytes())
with zipfile.ZipFile(io.BytesIO(data)) as archive:
    target.mkdir(mode=0o700,parents=True,exist_ok=False)
    for name in ('debug.keystore','private-build.json'):
        (target/name).write_bytes(archive.read(name))
print("Restored to",target)
