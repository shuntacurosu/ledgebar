from pathlib import Path

runs = Path("runs.txt")
runs.write_text(str(int(runs.read_text()) + 1 if runs.exists() else 1), encoding="utf-8")
print("GAMMA one")
print("\033[96mGAMMA\033[0m \033[44mtwo\033[0m")
print("---")
print("Gamma item")
