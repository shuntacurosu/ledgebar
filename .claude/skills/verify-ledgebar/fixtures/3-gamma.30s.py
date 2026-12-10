from pathlib import Path

runs = Path("runs.txt")
runs.write_text(str(int(runs.read_text()) + 1 if runs.exists() else 1), encoding="utf-8")
print("GAMMA one")
print("GAMMA two")
print("---")
print("Gamma item")
