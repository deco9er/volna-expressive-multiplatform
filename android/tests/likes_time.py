"""Test the duration formatter directly from the shared implementation."""
from pathlib import Path
import tempfile, subprocess
source = (Path(__file__).resolve().parents[1] / "src/pages.rs").read_text(encoding="utf-8")
code = source[source.index("fn total_time("):source.index("pub fn tracks_word(")]
with tempfile.TemporaryDirectory() as folder:
    main = Path(folder) / "likes.rs"
    main.write_text(code + """
fn main() {
    assert_eq!(total_time([].into_iter()), "0 с");
    assert_eq!(total_time([1001,1999].into_iter()), "3 с");
    assert_eq!(total_time([59999,1].into_iter()), "1 мин 00 с");
    assert_eq!(total_time([3600000,60000,1000].into_iter()), "1 ч 01 мин 01 с");
    assert_eq!(total_time([90000000].into_iter()), "25 ч 00 мин 00 с");
}
""", encoding="utf-8")
    subprocess.run(["rustc", "--edition=2021", main, "-o", "likes.exe"], cwd=folder, check=True)
    subprocess.run([Path(folder) / "likes.exe"], cwd=folder, check=True)
print("Duration tests passed")
